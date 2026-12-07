#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern int read(int fd, void *buf, unsigned int count);
extern int open(const char *pathname, int flags, ...);
extern int close(int fd);
extern int unlink(const char *pathname);
extern int ftruncate(int fd, long length);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int dlclose(void *handle);
extern int access(const char *pathname, int mode);
extern void _exit(int status);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern int strlen(const char *s);
extern void *malloc(size_t size);
extern void free(void *ptr);
extern void *mmap(void *addr, size_t length, int prot, int flags, int fd, long offset);
extern int munmap(void *addr, size_t length);
extern int memcpy(void *dest, const void *src, size_t n);
extern int memset(void *s, int c, size_t n);
extern unsigned int sleep(unsigned int seconds);
extern int usleep(unsigned int usec);

#define PROT_READ  0x1
#define PROT_WRITE 0x2
#define MAP_SHARED 0x01
#define O_RDONLY 00
#define O_WRONLY 01
#define O_RDWR   02
#define O_CREAT 0100
#define O_TRUNC 01000
#define O_NONBLOCK 04000

#define LOG(s) write(2, s, sizeof(s) - 1)
#define CAMERA_MSG_PREVIEW_FRAME  0x0010
#define CAMERA_MSG_ERROR          0x0001

#define CAM_WIDTH  640
#define CAM_HEIGHT 480
#define CAM_FRAME_SIZE (CAM_WIDTH * CAM_HEIGHT * 3 / 2) // 460800 bytes

struct hw_module_t;
struct hw_device_t {
    unsigned int tag;
    unsigned int version;
    struct hw_module_t *module;
    unsigned int reserved[12];
    int (*close)(struct hw_device_t *device);
};
struct hw_module_methods_t {
    int (*open)(const struct hw_module_t *module, const char *id, struct hw_device_t **device);
};
struct hw_module_t {
    unsigned int tag;
    unsigned short module_api_version;
    unsigned short hal_api_version;
    const char *id;
    const char *name;
    const char *author;
    struct hw_module_methods_t *methods;
    void *dso;
    unsigned int reserved[32 - 7];
};
struct camera_module_callbacks {
    void (*camera_device_status_change)(const struct camera_module_callbacks *callbacks, int camera_id, int new_status);
    void (*torch_mode_status_change)(const struct camera_module_callbacks *callbacks, const char *camera_id, int new_status);
};
static void cb_dev_status(const struct camera_module_callbacks *callbacks, int camera_id, int new_status) {}
static void cb_torch_status(const struct camera_module_callbacks *callbacks, const char *camera_id, int new_status) {}

static struct camera_module_callbacks g_cbs = {
    .camera_device_status_change = cb_dev_status,
    .torch_mode_status_change = cb_torch_status,
};

struct camera_memory;
typedef void (*camera_release_memory)(struct camera_memory *mem);
typedef struct camera_memory {
    void *data;
    size_t size;
    void *handle;
    camera_release_memory release;
} camera_memory_t;

typedef void (*camera_notify_callback)(int msg_type, int ext1, int ext2, void *user);
typedef void (*camera_data_callback)(int msg_type, const camera_memory_t *data, unsigned int index, void *metadata, void *user);
typedef void (*camera_data_timestamp_callback)(long long timestamp, int msg_type, const camera_memory_t *data, unsigned int index, void *user);
typedef camera_memory_t *(*camera_request_memory)(int fd, size_t buf_size, unsigned int num_bufs, void *user);

struct camera_device {
    struct hw_device_t common;
    void **ops;
    void *priv;
};

// Shared memory layout
struct cam_shm_header {
    unsigned int magic;        // 0x52494B41 "RIKA"
    unsigned int seq;          // Frame counter
    unsigned int width;        // 640
    unsigned int height;       // 480
    unsigned int format;       // 0x11 (NV21)
    unsigned int camera_id;    // 0 = Rear, 1 = Front
    unsigned int frame_size;   // 460800
    unsigned int active_idx;   // 0 or 1
    unsigned int status;       // 1 = streaming, 0 = stopped
};

struct cam_shm_layout {
    struct cam_shm_header header;
    unsigned char buffers[2][CAM_FRAME_SIZE];
};

static struct cam_shm_layout *g_shm = NULL;
static volatile int g_cur_cam_id = 0;
static struct camera_device *g_dev = NULL;
static struct hw_module_t *g_hmi = NULL;

static void release_mem(camera_memory_t *mem) {}
static camera_memory_t *req_mem(int fd, size_t buf_size, unsigned int num_bufs, void *user) {
    camera_memory_t *mem = (camera_memory_t *)malloc(sizeof(camera_memory_t));
    if (!mem) return NULL;
    mem->size = buf_size * num_bufs;
    mem->handle = NULL;
    mem->release = release_mem;
    if (fd >= 0) {
        mem->data = mmap(NULL, mem->size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    } else {
        mem->data = malloc(mem->size);
    }
    return mem;
}

static void notify_cb(int msg_type, int ext1, int ext2, void *user) {}

static void data_cb(int msg_type, const camera_memory_t *data, unsigned int index, void *metadata, void *user) {
    if (!data || !data->data || data->size < CAM_FRAME_SIZE || !g_shm) return;

    // Double buffer switch
    unsigned int next_idx = 1 - g_shm->header.active_idx;
    memcpy(g_shm->buffers[next_idx], data->data, CAM_FRAME_SIZE);

    g_shm->header.active_idx = next_idx;
    g_shm->header.camera_id = g_cur_cam_id;
    g_shm->header.seq++;
    g_shm->header.status = 1;

    // Also write to /tmp/cam_frame.raw periodically for compatibility
    if ((g_shm->header.seq % 5) == 0) {
        int f = open("/tmp/cam_frame.raw", O_WRONLY | O_CREAT | O_TRUNC, 0666);
        if (f >= 0) {
            write(f, data->data, CAM_FRAME_SIZE);
            close(f);
        }
    }
}

static void timestamp_cb(long long timestamp, int msg_type, const camera_memory_t *data, unsigned int index, void *user) {}

static struct camera_device *open_and_start_cam(int cam_id) {
    if (!g_hmi) return NULL;
    char id_str[4];
    snprintf(id_str, sizeof(id_str), "%d", cam_id);

    struct camera_device *dev = NULL;
    int rc = g_hmi->methods->open(g_hmi, id_str, (struct hw_device_t **)&dev);
    if (rc != 0 || !dev) {
        char buf[64];
        int len = snprintf(buf, sizeof(buf), "Bridge: failed to open camera %d rc=%d\n", cam_id, rc);
        write(2, buf, len);
        return NULL;
    }

    LOG("Bridge: camera opened successfully!\n");

    void **ops = dev->ops;
    void (*dev_set_callbacks)(struct camera_device *, camera_notify_callback, camera_data_callback, camera_data_timestamp_callback, camera_request_memory, void *) = (void (*)(struct camera_device *, camera_notify_callback, camera_data_callback, camera_data_timestamp_callback, camera_request_memory, void *))ops[1];
    void (*enable_msg_type)(struct camera_device *, int) = (void (*)(struct camera_device *, int))ops[2];
    int (*start_preview)(struct camera_device *) = (int (*)(struct camera_device *))ops[5];
    int (*set_params)(struct camera_device *, const char *) = (int (*)(struct camera_device *, const char *))ops[17];
    char *(*get_params)(struct camera_device *) = (char *(*)(struct camera_device *))ops[18];
    void (*put_params)(struct camera_device *, char *) = (void (*)(struct camera_device *, char *))ops[19];

    char *p = get_params(dev);
    if (p) {
        int orig_len = strlen(p);
        char *new_params = (char *)malloc(orig_len + 512);
        snprintf(new_params, orig_len + 512, "%s;no-display-mode=1;preview-size=640x480;preview-format=yuv420sp", p);
        set_params(dev, new_params);
        free(new_params);
        put_params(dev, p);
    }
    dev_set_callbacks(dev, notify_cb, data_cb, timestamp_cb, req_mem, NULL);
    enable_msg_type(dev, CAMERA_MSG_PREVIEW_FRAME | CAMERA_MSG_ERROR);
    int prc = start_preview(dev);
    if (prc != 0) {
        LOG("Bridge: start_preview failed\n");
    } else {
        LOG("Bridge: preview started successfully!\n");
    }
    g_cur_cam_id = cam_id;
    return dev;
}

static void stop_and_close_cam(struct camera_device *dev) {
    if (!dev) return;
    void (*stop_preview)(struct camera_device *) = (void (*)(struct camera_device *))dev->ops[6];
    if (stop_preview) stop_preview(dev);
    if (dev->common.close) dev->common.close((struct hw_device_t *)dev);
}

int main() {
    LOG("Rikka OS Camera Bridge starting...\n");

    // Initialize shared memory
    int shm_fd = open("/tmp/cam_frame.shm", O_RDWR | O_CREAT, 0666);
    if (shm_fd < 0) {
        LOG("Bridge: failed to create /tmp/cam_frame.shm\n");
        _exit(1);
    }
    ftruncate(shm_fd, sizeof(struct cam_shm_layout));
    g_shm = (struct cam_shm_layout *)mmap(NULL, sizeof(struct cam_shm_layout), PROT_READ | PROT_WRITE, MAP_SHARED, shm_fd, 0);
    if (!g_shm || g_shm == (void *)-1) {
        LOG("Bridge: mmap failed\n");
        _exit(2);
    }
    memset(g_shm, 0, sizeof(struct cam_shm_layout));
    g_shm->header.magic = 0x52494B41; // "RIKA"
    g_shm->header.width = CAM_WIDTH;
    g_shm->header.height = CAM_HEIGHT;
    g_shm->header.format = 0x11;
    g_shm->header.frame_size = CAM_FRAME_SIZE;

    // Wait for Qualcomm mm-qcamera-daemon to finish hardware probing
    LOG("Bridge: waiting for Qualcomm camera sensors to probe...\n");
    void *libmm = NULL;
    for (int t = 0; t < 60; t++) {
        libmm = dlopen("/system/vendor/lib/libmmcamera_interface.so", 2);
        if (!libmm) libmm = dlopen("/vendor/lib/libmmcamera_interface.so", 2);
        if (libmm) {
            int (*get_mm_cams)(void) = (int (*)(void))dlsym(libmm, "get_num_of_cameras");
            if (get_mm_cams) {
                int n_sensors = get_mm_cams();
                if (n_sensors >= 2) {
                    char m_buf[64];
                    int m_len = snprintf(m_buf, sizeof(m_buf), "Bridge: mm-camera confirmed %d sensors ready!\n", n_sensors);
                    write(2, m_buf, m_len);
                    dlclose(libmm);
                    libmm = NULL;
                    break;
                }
            }
            dlclose(libmm);
            libmm = NULL;
        }
        usleep(250000); // 250ms
    }

    LOG("Bridge: connecting to camera hardware HAL...\n");
    usleep(200000); // 200ms stabilization delay

    // Load HAL
    void *handle = NULL;
    int n_cams = 0;
    while (1) {
        handle = dlopen("/lib/camera.msm8937.patched.so", 2);
        if (!handle) handle = dlopen("/tmp/camera.msm8937.so", 2);
        if (!handle) handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
        if (!handle) handle = dlopen("/vendor/lib/hw/camera.msm8937.so", 2);
        if (handle) {
            g_hmi = (struct hw_module_t *)dlsym(handle, "HMI");
            if (g_hmi) {
                unsigned int *raw = (unsigned int *)g_hmi;
                int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
                int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];
                n_cams = get_number_of_cameras();
                if (n_cams > 0) {
                    set_callbacks(&g_cbs);
                    char c_buf[64];
                    int c_len = snprintf(c_buf, sizeof(c_buf), "Bridge: detected %d cameras\n", n_cams);
                    write(2, c_buf, c_len);
                    break;
                }
            }
            dlclose(handle);
            handle = NULL;
            g_hmi = NULL;
        }
        LOG("Bridge: cameras not ready in HAL, restarting bridge process...\n");
        _exit(42); // Exit cleanly so supervisor respawns with clean address space
    }

    // Start with Camera 0 (Rear)
    LOG("Bridge: starting Camera 0 (Rear)...\n");
    g_dev = open_and_start_cam(0);

    // Command loop with auto-reconnect
    int retry_counter = 0;
    while (1) {
        usleep(50000); // 50ms polling

        // If camera device isn't open, retry opening periodically
        if (!g_dev) {
            retry_counter++;
            if (retry_counter >= 10) { // every 500ms
                retry_counter = 0;
                if (g_hmi) {
                    g_dev = open_and_start_cam(g_cur_cam_id);
                }
            }
        }

        int cmd_fd = open("/tmp/cam_cmd", O_RDONLY | O_NONBLOCK);
        if (cmd_fd >= 0) {
            char cmd_buf[32];
            int n = read(cmd_fd, cmd_buf, sizeof(cmd_buf) - 1);
            close(cmd_fd);
            unlink("/tmp/cam_cmd");

            if (n > 0) {
                cmd_buf[n] = '\0';
                if (cmd_buf[0] == '0' && (g_cur_cam_id != 0 || !g_dev)) {
                    LOG("Bridge: switching to Camera 0 (Rear)\n");
                    if (g_shm) g_shm->header.status = 0;
                    stop_and_close_cam(g_dev);
                    g_dev = NULL;
                    usleep(250000);
                    g_dev = open_and_start_cam(0);
                } else if (cmd_buf[0] == '1' && (g_cur_cam_id != 1 || !g_dev)) {
                    LOG("Bridge: switching to Camera 1 (Front)\n");
                    if (g_shm) g_shm->header.status = 0;
                    stop_and_close_cam(g_dev);
                    g_dev = NULL;
                    usleep(250000);
                    g_dev = open_and_start_cam(1);
                } else if (cmd_buf[0] == 'q') {
                    LOG("Bridge: received quit command\n");
                    break;
                }
            }
        }
    }

    if (g_shm) g_shm->header.status = 0;
    stop_and_close_cam(g_dev);
    munmap(g_shm, sizeof(struct cam_shm_layout));
    close(shm_fd);
    LOG("Bridge: stopped cleanly.\n");
    _exit(0);
    return 0;
}

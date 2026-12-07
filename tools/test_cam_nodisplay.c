#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern int open(const char *pathname, int flags, ...);
extern int close(int fd);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern const char *dlerror(void);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern int strlen(const char *s);
extern void *malloc(size_t size);
extern void free(void *ptr);
extern void *mmap(void *addr, size_t length, int prot, int flags, int fd, long offset);
extern int munmap(void *addr, size_t length);
extern unsigned int sleep(unsigned int seconds);

#define PROT_READ  0x1
#define PROT_WRITE 0x2
#define MAP_SHARED 0x01
#define O_WRONLY 01
#define O_CREAT 0100
#define O_TRUNC 01000

#define LOG(s) write(2, s, sizeof(s) - 1)

#define CAMERA_MSG_ERROR          0x0001
#define CAMERA_MSG_SHUTTER        0x0002
#define CAMERA_MSG_FOCUS          0x0004
#define CAMERA_MSG_ZOOM           0x0008
#define CAMERA_MSG_PREVIEW_FRAME  0x0010
#define CAMERA_MSG_VIDEO_FRAME    0x0020
#define CAMERA_MSG_ALL_MSGS       0xFFFF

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
    void *data;                    // 0x0
    size_t size;                   // 0x4
    void *handle;                  // 0x8
    camera_release_memory release; // 0xc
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

// DO NOT free the memory here! It is reused across frames!
static void release_mem(camera_memory_t *mem) {}

static camera_memory_t *req_mem(int fd, size_t buf_size, unsigned int num_bufs, void *user) {
    camera_memory_t *mem = (camera_memory_t *)malloc(sizeof(camera_memory_t));
    if (!mem) return NULL;
    mem->size = buf_size * num_bufs;
    mem->handle = NULL;
    mem->release = release_mem;

    if (fd >= 0) {
        mem->data = mmap(NULL, mem->size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (mem->data == (void *)-1) {
            free(mem);
            return NULL;
        }
    } else {
        mem->data = malloc(mem->size);
        if (!mem->data) {
            free(mem);
            return NULL;
        }
    }
    return mem;
}

static void notify_cb(int msg_type, int ext1, int ext2, void *user) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "notify_cb: msg=0x%x\n", msg_type);
    write(2, buf, len);
}

static volatile int g_frame_count = 0;

static void data_cb(int msg_type, const camera_memory_t *data, unsigned int index, void *metadata, void *user) {
    g_frame_count++;
    if (g_frame_count == 1 || g_frame_count % 15 == 0) {
        char buf[128];
        int len = snprintf(buf, sizeof(buf), "FRAME #%d: msg=0x%x size=%zu data=%p idx=%u\n",
                           g_frame_count, msg_type, data ? data->size : 0, data ? data->data : NULL, index);
        write(2, buf, len);
    }

    if (data && data->data) {
        int f = open("/tmp/live_frame.raw", O_WRONLY | O_CREAT | O_TRUNC, 0666);
        if (f >= 0) {
            write(f, data->data, data->size);
            close(f);
        }
    }
}

static void timestamp_cb(long long timestamp, int msg_type, const camera_memory_t *data, unsigned int index, void *user) {}

int main(int argc, char **argv) {
    const char *cam_id = "0";
    if (argc > 1) cam_id = argv[1];

    LOG("Loading camera HAL...\n");
    void *handle = dlopen("/tmp/camera.msm8937.so", 2);
    if (!handle) return 1;

    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    if (!hmi) return 2;

    unsigned int *raw = (unsigned int *)hmi;
    int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
    int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];

    get_number_of_cameras();
    set_callbacks(&g_cbs);

    struct camera_device *dev = NULL;
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "Opening camera %s...\n", cam_id);
    write(2, buf, len);

    int rc = hmi->methods->open(hmi, cam_id, (struct hw_device_t **)&dev);
    if (rc != 0 || !dev) {
        LOG("Failed to open camera!\n");
        return 3;
    }
    LOG("Camera opened successfully!\n");

    void **ops = dev->ops;
    void (*dev_set_callbacks)(struct camera_device *, camera_notify_callback, camera_data_callback, camera_data_timestamp_callback, camera_request_memory, void *) = (void (*)(struct camera_device *, camera_notify_callback, camera_data_callback, camera_data_timestamp_callback, camera_request_memory, void *))ops[1];
    void (*enable_msg_type)(struct camera_device *, int) = (void (*)(struct camera_device *, int))ops[2];
    int (*start_preview)(struct camera_device *) = (int (*)(struct camera_device *))ops[5];
    void (*stop_preview)(struct camera_device *) = (void (*)(struct camera_device *))ops[6];
    int (*set_params)(struct camera_device *, const char *) = (int (*)(struct camera_device *, const char *))ops[17];
    char *(*get_params)(struct camera_device *) = (char *(*)(struct camera_device *))ops[18];
    void (*put_params)(struct camera_device *, char *) = (void (*)(struct camera_device *, char *))ops[19];

    const char *res = (cam_id[0] == '1') ? "1920x1080" : "640x480";
    if (argc > 2) res = argv[2];

    // Set parameters
    if (get_params && set_params) {
        char *p = get_params(dev);
        if (p) {
            int orig_len = strlen(p);
            char *new_params = (char *)malloc(orig_len + 512);
            int n = snprintf(new_params, orig_len + 512, "%s;no-display-mode=1;preview-size=%s;preview-format=yuv420sp", p, res);
            char msg[128];
            int mlen = snprintf(msg, sizeof(msg), "Calling set_parameters with preview-size=%s...\n", res);
            write(2, msg, mlen);
            int prc = set_params(dev, new_params);
            len = snprintf(buf, sizeof(buf), "set_parameters rc=%d\n", prc);
            write(2, buf, len);
            free(new_params);
            put_params(dev, p);
        }
    }

    LOG("Setting callbacks...\n");
    if (dev_set_callbacks) {
        dev_set_callbacks(dev, notify_cb, data_cb, timestamp_cb, req_mem, NULL);
    }

    LOG("Enabling CAMERA_MSG_PREVIEW_FRAME...\n");
    if (enable_msg_type) {
        enable_msg_type(dev, CAMERA_MSG_PREVIEW_FRAME | CAMERA_MSG_ERROR);
    }

    LOG("Starting preview...\n");
    if (start_preview) {
        int prc = start_preview(dev);
        len = snprintf(buf, sizeof(buf), "start_preview rc=%d\n", prc);
        write(2, buf, len);
    }

    LOG("Streaming frames for 2 seconds...\n");
    sleep(5);

    len = snprintf(buf, sizeof(buf), "Finished! Total frames captured: %d\n", g_frame_count);
    write(2, buf, len);

    LOG("Stopping preview...\n");
    if (stop_preview) stop_preview(dev);
    if (dev->common.close) dev->common.close((struct hw_device_t *)dev);
    LOG("Camera closed. Done!\n");
    return 0;
}

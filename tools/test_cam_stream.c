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
#define MAP_ANONYMOUS 0x20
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

static void cb_dev_status(const struct camera_module_callbacks *callbacks, int camera_id, int new_status) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "EVENT: dev_status cam=%d st=%d\n", camera_id, new_status);
    write(2, buf, len);
}

static void cb_torch_status(const struct camera_module_callbacks *callbacks, const char *camera_id, int new_status) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "EVENT: torch_status cam=%s st=%d\n", camera_id, new_status);
    write(2, buf, len);
}

static struct camera_module_callbacks g_cbs = {
    .camera_device_status_change = cb_dev_status,
    .torch_mode_status_change = cb_torch_status,
};

struct camera_memory;
typedef void (*camera_release_memory)(struct camera_memory *mem);

typedef struct camera_memory {
    void *data;
    size_t size;
    int fd;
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

static void release_mem(camera_memory_t *mem) {
    if (!mem) return;
    if (mem->data) {
        if (mem->fd >= 0) {
            munmap(mem->data, mem->size);
        } else {
            free(mem->data);
        }
    }
    free(mem);
}

static camera_memory_t *req_mem(int fd, size_t buf_size, unsigned int num_bufs, void *user) {
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "req_mem called: fd=%d buf_size=%zu num_bufs=%u\n", fd, buf_size, num_bufs);
    write(2, buf, len);

    camera_memory_t *mem = (camera_memory_t *)malloc(sizeof(camera_memory_t));
    if (!mem) return NULL;
    mem->fd = fd;
    mem->size = buf_size * num_bufs;
    mem->handle = NULL;
    mem->release = release_mem;

    if (fd >= 0) {
        mem->data = mmap(NULL, mem->size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        if (mem->data == (void *)-1) {
            LOG("mmap failed for req_mem\n");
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
    int len = snprintf(buf, sizeof(buf), "notify_cb: msg=0x%x ext1=%d ext2=%d\n", msg_type, ext1, ext2);
    write(2, buf, len);
}

static volatile int g_frame_count = 0;

static void data_cb(int msg_type, const camera_memory_t *data, unsigned int index, void *metadata, void *user) {
    g_frame_count++;
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "DATA_CB #%d: msg=0x%x size=%zu data=%p idx=%u\n",
                       g_frame_count, msg_type, data ? data->size : 0, data ? data->data : NULL, index);
    write(2, buf, len);
}

static void timestamp_cb(long long timestamp, int msg_type, const camera_memory_t *data, unsigned int index, void *user) {
    g_frame_count++;
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "TIMESTAMP_CB #%d: msg=0x%x size=%zu ts=%lld\n",
                       g_frame_count, msg_type, data ? data->size : 0, timestamp);
    write(2, buf, len);
}

int main(int argc, char **argv) {
    const char *cam_id = "0";
    if (argc > 1) cam_id = argv[1];

    LOG("Loading camera HAL...\n");
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    if (!handle) {
        LOG("dlopen failed\n");
        return 1;
    }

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
    void (*dev_set_callbacks)(struct camera_device *,
                              camera_notify_callback,
                              camera_data_callback,
                              camera_data_timestamp_callback,
                              camera_request_memory,
                              void *) = (void (*)(struct camera_device *,
                                                  camera_notify_callback,
                                                  camera_data_callback,
                                                  camera_data_timestamp_callback,
                                                  camera_request_memory,
                                                  void *))ops[1];

    void (*enable_msg_type)(struct camera_device *, int) = (void (*)(struct camera_device *, int))ops[2];
    int (*start_preview)(struct camera_device *) = (int (*)(struct camera_device *))ops[5];
    void (*stop_preview)(struct camera_device *) = (void (*)(struct camera_device *))ops[6];
    int (*start_recording)(struct camera_device *) = (int (*)(struct camera_device *))ops[9];
    void (*stop_recording)(struct camera_device *) = (void (*)(struct camera_device *))ops[10];

    LOG("Setting device callbacks...\n");
    if (dev_set_callbacks) {
        dev_set_callbacks(dev, notify_cb, data_cb, timestamp_cb, req_mem, NULL);
    }

    LOG("Enabling CAMERA_MSG_ALL_MSGS...\n");
    if (enable_msg_type) {
        enable_msg_type(dev, CAMERA_MSG_ALL_MSGS);
    }

    LOG("Calling start_preview()...\n");
    if (start_preview) {
        int prc = start_preview(dev);
        len = snprintf(buf, sizeof(buf), "start_preview returned: %d\n", prc);
        write(2, buf, len);
    }

    LOG("Calling start_recording()...\n");
    if (start_recording) {
        int rrc = start_recording(dev);
        len = snprintf(buf, sizeof(buf), "start_recording returned: %d\n", rrc);
        write(2, buf, len);
    }

    LOG("Waiting for frames (3 seconds)...\n");
    sleep(3);

    len = snprintf(buf, sizeof(buf), "Total frames received: %d\n", g_frame_count);
    write(2, buf, len);

    if (stop_recording) stop_recording(dev);
    if (stop_preview) stop_preview(dev);
    if (dev->common.close) dev->common.close((struct hw_device_t *)dev);
    LOG("Done!\n");
    return 0;
}

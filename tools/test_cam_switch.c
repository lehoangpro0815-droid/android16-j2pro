#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern int open(const char *pathname, int flags, ...);
extern int close(int fd);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern int strlen(const char *s);
extern void *malloc(size_t size);
extern void free(void *ptr);
extern void *mmap(void *addr, size_t length, int prot, int flags, int fd, long offset);
extern unsigned int sleep(unsigned int seconds);
extern int usleep(unsigned int usec);

#define PROT_READ  0x1
#define PROT_WRITE 0x2
#define MAP_SHARED 0x01
#define O_WRONLY 01
#define O_CREAT 0100
#define O_TRUNC 01000

#define LOG(s) write(2, s, sizeof(s) - 1)
#define CAMERA_MSG_PREVIEW_FRAME  0x0010
#define CAMERA_MSG_ERROR          0x0001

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

static volatile int g_frames = 0;
static void notify_cb(int msg_type, int ext1, int ext2, void *user) {}
static void data_cb(int msg_type, const camera_memory_t *data, unsigned int index, void *metadata, void *user) {
    g_frames++;
}
static void timestamp_cb(long long timestamp, int msg_type, const camera_memory_t *data, unsigned int index, void *user) {}

static struct camera_device *start_cam(struct hw_module_t *hmi, const char *id) {
    struct camera_device *dev = NULL;
    int rc = hmi->methods->open(hmi, id, (struct hw_device_t **)&dev);
    if (rc != 0 || !dev) return NULL;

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
    start_preview(dev);
    return dev;
}

static void stop_cam(struct camera_device *dev) {
    if (!dev) return;
    void (*stop_preview)(struct camera_device *) = (void (*)(struct camera_device *))dev->ops[6];
    if (stop_preview) stop_preview(dev);
    if (dev->common.close) dev->common.close((struct hw_device_t *)dev);
}

int main() {
    void *handle = dlopen("/tmp/camera.msm8937.so", 2);
    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    unsigned int *raw = (unsigned int *)hmi;
    int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
    int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];
    get_number_of_cameras();
    set_callbacks(&g_cbs);

    char buf[128];
    // Start Camera 0 (Rear)
    LOG("Testing Camera 0 (Rear)...\n");
    g_frames = 0;
    struct camera_device *dev0 = start_cam(hmi, "0");
    sleep(2);
    int len = snprintf(buf, sizeof(buf), "Camera 0 frames: %d\n", g_frames);
    write(2, buf, len);
    stop_cam(dev0);
    LOG("Camera 0 stopped.\n");

    usleep(200000); // 200ms delay between switches

    // Start Camera 1 (Front)
    LOG("Testing Camera 1 (Front)...\n");
    g_frames = 0;
    struct camera_device *dev1 = start_cam(hmi, "1");
    sleep(2);
    len = snprintf(buf, sizeof(buf), "Camera 1 frames: %d\n", g_frames);
    write(2, buf, len);
    stop_cam(dev1);
    LOG("Camera 1 stopped. Success!\n");
    return 0;
}

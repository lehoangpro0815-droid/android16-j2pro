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

#define LOG(s) write(2, s, sizeof(s) - 1)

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

struct preview_stream_ops;
typedef const void *buffer_handle_t;

struct preview_stream_ops {
    int (*dequeue_buffer)(struct preview_stream_ops *w, buffer_handle_t **buffer, int *stride);
    int (*enqueue_buffer)(struct preview_stream_ops *w, buffer_handle_t *buffer);
    int (*cancel_buffer)(struct preview_stream_ops *w, buffer_handle_t *buffer);
    int (*set_buffer_count)(struct preview_stream_ops *w, int count);
    int (*set_buffers_geometry)(struct preview_stream_ops *w, int width, int height, int format);
    int (*set_crop)(struct preview_stream_ops *w, int left, int top, int right, int bottom);
    int (*set_timestamp)(struct preview_stream_ops *w, long long timestamp);
    int (*set_usage)(struct preview_stream_ops *w, int usage);
    int (*set_swap_interval)(struct preview_stream_ops *w, int interval);
    int (*get_min_undequeued_buffer_count)(const struct preview_stream_ops *w, int *count);
    int (*lock_buffer)(struct preview_stream_ops *w, buffer_handle_t *buffer);
};

static int mock_dequeue(struct preview_stream_ops *w, buffer_handle_t **buffer, int *stride) {
    LOG("mock_dequeue called\n");
    return -1;
}

static int mock_enqueue(struct preview_stream_ops *w, buffer_handle_t *buffer) {
    LOG("mock_enqueue called\n");
    return 0;
}

static int mock_cancel(struct preview_stream_ops *w, buffer_handle_t *buffer) { return 0; }

static int mock_set_buffer_count(struct preview_stream_ops *w, int count) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "mock_set_buffer_count: %d\n", count);
    write(2, buf, len);
    return 0;
}

static int mock_set_buffers_geometry(struct preview_stream_ops *w, int width, int height, int format) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "mock_set_buffers_geometry: %dx%d fmt=0x%x\n", width, height, format);
    write(2, buf, len);
    return 0;
}

static int mock_set_crop(struct preview_stream_ops *w, int left, int top, int right, int bottom) { return 0; }
static int mock_set_timestamp(struct preview_stream_ops *w, long long timestamp) { return 0; }
static int mock_set_usage(struct preview_stream_ops *w, int usage) { return 0; }
static int mock_set_swap_interval(struct preview_stream_ops *w, int interval) { return 0; }
static int mock_get_min_undequeued(const struct preview_stream_ops *w, int *count) {
    if (count) *count = 1;
    return 0;
}
static int mock_lock_buffer(struct preview_stream_ops *w, buffer_handle_t *buffer) { return 0; }

static struct preview_stream_ops g_mock_window = {
    .dequeue_buffer = mock_dequeue,
    .enqueue_buffer = mock_enqueue,
    .cancel_buffer = mock_cancel,
    .set_buffer_count = mock_set_buffer_count,
    .set_buffers_geometry = mock_set_buffers_geometry,
    .set_crop = mock_set_crop,
    .set_timestamp = mock_set_timestamp,
    .set_usage = mock_set_usage,
    .set_swap_interval = mock_set_swap_interval,
    .get_min_undequeued_buffer_count = mock_get_min_undequeued,
    .lock_buffer = mock_lock_buffer,
};

struct camera_device {
    struct hw_device_t common;
    void **ops;
    void *priv;
};

int main(int argc, char **argv) {
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    unsigned int *raw = (unsigned int *)hmi;
    int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
    int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];
    get_number_of_cameras();
    set_callbacks(&g_cbs);

    struct camera_device *dev = NULL;
    hmi->methods->open(hmi, "1", (struct hw_device_t **)&dev);
    if (!dev) return 1;

    LOG("Camera 1 opened!\n");
    // ops[0]: set_preview_window
    int (*set_preview_window)(struct camera_device *, struct preview_stream_ops *) = (int (*)(struct camera_device *, struct preview_stream_ops *))dev->ops[0];
    int (*start_preview)(struct camera_device *) = (int (*)(struct camera_device *))dev->ops[5];
    void (*stop_preview)(struct camera_device *) = (void (*)(struct camera_device *))dev->ops[6];

    if (set_preview_window) {
        LOG("Calling set_preview_window...\n");
        int rc = set_preview_window(dev, &g_mock_window);
        char buf[64];
        int len = snprintf(buf, sizeof(buf), "set_preview_window rc=%d\n", rc);
        write(2, buf, len);
    }

    if (start_preview) {
        LOG("Calling start_preview...\n");
        int rc = start_preview(dev);
        char buf[64];
        int len = snprintf(buf, sizeof(buf), "start_preview rc=%d\n", rc);
        write(2, buf, len);
    }

    if (stop_preview) stop_preview(dev);
    if (dev->common.close) dev->common.close((struct hw_device_t *)dev);
    return 0;
}

#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern const char *dlerror(void);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern int strlen(const char *s);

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

struct camera_device {
    struct hw_device_t common;
    void **ops;
    void *priv;
};

int main(int argc, char **argv) {
    const char *cam_id = "1";
    if (argc > 1) cam_id = argv[1];

    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    if (!handle) return 1;

    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    if (!hmi) return 2;

    unsigned int *raw = (unsigned int *)hmi;
    int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
    int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];
    
    get_number_of_cameras();
    set_callbacks(&g_cbs);

    struct camera_device *dev = NULL;
    int rc = hmi->methods->open(hmi, cam_id, (struct hw_device_t **)&dev);
    if (rc != 0 || !dev) {
        LOG("Failed to open camera\n");
        return 3;
    }

    char *(*get_params)(struct camera_device *) = (char *(*)(struct camera_device *))dev->ops[18];
    void (*put_params)(struct camera_device *, char *) = (void (*)(struct camera_device *, char *))dev->ops[19];

    if (get_params) {
        char *p = get_params(dev);
        if (p) {
            write(2, p, strlen(p));
            write(2, "\n", 1);
            if (put_params) put_params(dev, p);
        }
    }

    if (dev->common.close) {
        dev->common.close((struct hw_device_t *)dev);
    }
    return 0;
}

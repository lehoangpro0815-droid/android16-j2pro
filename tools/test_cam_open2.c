#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern const char *dlerror(void);
extern int snprintf(char *str, unsigned int size, const char *format, ...);

#define LOG(s) write(2, s, sizeof(s) - 1)

struct camera_info {
    int facing;
    int orientation;
    int device_version;
    const void *static_camera_characteristics;
    int resource_cost;
    char **conflicting_devices;
    size_t conflicting_devices_length;
};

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
    int len = snprintf(buf, sizeof(buf), "CALLBACK: dev_status cam=%d status=%d\n", camera_id, new_status);
    write(2, buf, len);
}

static void cb_torch_status(const struct camera_module_callbacks *callbacks, const char *camera_id, int new_status) {
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "CALLBACK: torch_status cam=%s status=%d\n", camera_id, new_status);
    write(2, buf, len);
}

static struct camera_module_callbacks g_cbs = {
    .camera_device_status_change = cb_dev_status,
    .torch_mode_status_change = cb_torch_status,
};

int main(int argc, char **argv) {
    LOG("STEP 1: dlopen camera HAL...\n");
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    if (!handle) {
        LOG("dlopen failed: ");
        LOG(dlerror());
        LOG("\n");
        return 1;
    }

    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    if (!hmi) {
        LOG("dlsym(HMI) failed!\n");
        return 2;
    }

    unsigned int *raw = (unsigned int *)hmi;
    int (*get_number_of_cameras)(void) = (int (*)(void))raw[32];
    int (*get_camera_info)(int, struct camera_info *) = (int (*)(int, struct camera_info *))raw[33];
    int (*set_callbacks)(const struct camera_module_callbacks *) = (int (*)(const struct camera_module_callbacks *))raw[34];

    LOG("STEP 2: calling get_number_of_cameras (initializes factory)...\n");
    int count = get_number_of_cameras();
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "Camera count: %d\n", count);
    write(2, buf, len);

    for (int i = 0; i < count; i++) {
        struct camera_info info = {0};
        int rc = get_camera_info(i, &info);
        len = snprintf(buf, sizeof(buf), "Camera %d: rc=%d facing=%d orientation=%d dev_ver=0x%x\n",
                       i, rc, info.facing, info.orientation, info.device_version);
        write(2, buf, len);
    }

    LOG("STEP 3: setting callbacks...\n");
    if (set_callbacks) {
        int rc = set_callbacks(&g_cbs);
        len = snprintf(buf, sizeof(buf), "set_callbacks rc = %d\n", rc);
        write(2, buf, len);
    }

    LOG("STEP 4: Opening camera 0 (rear)...\n");
    struct hw_device_t *dev0 = NULL;
    int rc0 = hmi->methods->open(hmi, "0", &dev0);
    len = snprintf(buf, sizeof(buf), "Camera 0 open result: rc=%d dev=%p\n", rc0, dev0);
    write(2, buf, len);

    if (dev0) {
        LOG("Camera 0 opened successfully!\n");
        if (dev0->close) {
            LOG("Closing camera 0...\n");
            dev0->close(dev0);
            LOG("Camera 0 closed.\n");
        }
    }

    LOG("STEP 5: Opening camera 1 (front)...\n");
    struct hw_device_t *dev1 = NULL;
    int rc1 = hmi->methods->open(hmi, "1", &dev1);
    len = snprintf(buf, sizeof(buf), "Camera 1 open result: rc=%d dev=%p\n", rc1, dev1);
    write(2, buf, len);

    if (dev1) {
        LOG("Camera 1 opened successfully!\n");
        if (dev1->close) {
            LOG("Closing camera 1...\n");
            dev1->close(dev1);
            LOG("Camera 1 closed.\n");
        }
    }

    LOG("Done!\n");
    return 0;
}

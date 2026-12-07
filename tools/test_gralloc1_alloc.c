#include <stddef.h>

extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int snprintf(char *str, unsigned int size, const char *format, ...);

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

struct gralloc1_device {
    struct hw_device_t common;
    void (*getCapabilities)(struct gralloc1_device *device, unsigned int *outCount, int *outCapabilities);
    void *(*getFunction)(struct gralloc1_device *device, int function);
};

int main(int argc, char **argv) {
    LOG("Loading gralloc...\n");
    void *handle = dlopen("/system/vendor/lib/hw/gralloc.msm8937.so", 2);
    if (!handle) return 1;

    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(handle, "HMI");
    if (!hmi) return 2;

    struct gralloc1_device *gdev = NULL;
    int rc = hmi->methods->open(hmi, "gralloc", (struct hw_device_t **)&gdev);
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "open rc=%d gdev=%p\n", rc, gdev);
    write(2, buf, len);

    if (gdev && gdev->getFunction) {
        for (int i = 0; i <= 21; i++) {
            void *fn = gdev->getFunction(gdev, i);
            len = snprintf(buf, sizeof(buf), "func[%d] = %p\n", i, fn);
            write(2, buf, len);
        }
    }

    if (gdev && gdev->common.close) gdev->common.close((struct hw_device_t *)gdev);
    LOG("Done!\n");
    return 0;
}

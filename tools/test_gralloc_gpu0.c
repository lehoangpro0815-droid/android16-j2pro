
#include <stddef.h>
extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int snprintf(char *str, unsigned int size, const char *format, ...);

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

struct alloc_device_t {
    struct hw_device_t common;
    int (*alloc)(struct alloc_device_t *dev, int w, int h, int format, int usage, const void **handle, int *stride);
    int (*free)(struct alloc_device_t *dev, const void *handle);
    void (*dump)(struct alloc_device_t *dev, char *buff, int buff_len);
    void *reserved[7];
};

int main() {
    void *h = dlopen("/system/vendor/lib/hw/gralloc.msm8937.so", 2);
    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(h, "HMI");
    struct alloc_device_t *dev = NULL;
    int rc = hmi->methods->open(hmi, "gpu0", (struct hw_device_t **)&dev);
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "open(gpu0) rc=%d dev=%p alloc=%p\n", rc, dev, dev ? dev->alloc : NULL);
    write(2, buf, len);
    if (dev && dev->alloc) {
        const void *handle = NULL;
        int stride = 0;
        int arc = dev->alloc(dev, 640, 480, 0x11, 0x3, &handle, &stride);
        len = snprintf(buf, sizeof(buf), "alloc(640x480) rc=%d handle=%p stride=%d\n", arc, handle, stride);
        write(2, buf, len);
    }
    return 0;
}

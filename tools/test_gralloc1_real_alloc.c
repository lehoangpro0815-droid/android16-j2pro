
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

typedef unsigned long long gralloc1_buffer_descriptor_t;
typedef const void *buffer_handle_t;

typedef int (*gralloc1_create_descriptor_fn)(struct gralloc1_device *dev, gralloc1_buffer_descriptor_t *outDesc);
typedef int (*gralloc1_set_dimensions_fn)(struct gralloc1_device *dev, gralloc1_buffer_descriptor_t desc, unsigned int w, unsigned int h);
typedef int (*gralloc1_set_format_fn)(struct gralloc1_device *dev, gralloc1_buffer_descriptor_t desc, int format);
typedef int (*gralloc1_set_consumer_usage_fn)(struct gralloc1_device *dev, gralloc1_buffer_descriptor_t desc, unsigned long long usage);
typedef int (*gralloc1_set_producer_usage_fn)(struct gralloc1_device *dev, gralloc1_buffer_descriptor_t desc, unsigned long long usage);
typedef int (*gralloc1_allocate_fn)(struct gralloc1_device *dev, unsigned int numDescriptors, const gralloc1_buffer_descriptor_t *descriptors, buffer_handle_t *outBuffers);

int main() {
    void *h = dlopen("/system/vendor/lib/hw/gralloc.msm8937.so", 2);
    struct hw_module_t *hmi = (struct hw_module_t *)dlsym(h, "HMI");
    struct gralloc1_device *gdev = NULL;
    hmi->methods->open(hmi, "gralloc", (struct hw_device_t **)&gdev);

    gralloc1_create_descriptor_fn create_desc = (gralloc1_create_descriptor_fn)gdev->getFunction(gdev, 1);
    gralloc1_set_consumer_usage_fn set_cons = (gralloc1_set_consumer_usage_fn)gdev->getFunction(gdev, 3);
    gralloc1_set_dimensions_fn set_dims = (gralloc1_set_dimensions_fn)gdev->getFunction(gdev, 4);
    gralloc1_set_format_fn set_fmt = (gralloc1_set_format_fn)gdev->getFunction(gdev, 5);
    gralloc1_set_producer_usage_fn set_prod = (gralloc1_set_producer_usage_fn)gdev->getFunction(gdev, 6);
    gralloc1_allocate_fn allocate = (gralloc1_allocate_fn)gdev->getFunction(gdev, 13);

    gralloc1_buffer_descriptor_t desc = 0;
    int rc = create_desc(gdev, &desc);
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "create_desc rc=%d desc=%llu\n", rc, desc);
    write(2, buf, len);

    set_dims(gdev, desc, 640, 480);
    set_fmt(gdev, desc, 0x11); // NV21
    set_cons(gdev, desc, 0x2 | 0x1); // CPU read | GPU read
    set_prod(gdev, desc, 0x200 | 0x2); // CAMERA | CPU write

    buffer_handle_t buf_handle = NULL;
    rc = allocate(gdev, 1, &desc, &buf_handle);
    len = snprintf(buf, sizeof(buf), "allocate rc=%d handle=%p\n", rc, buf_handle);
    write(2, buf, len);

    if (buf_handle) {
        int *raw = (int *)buf_handle;
        len = snprintf(buf, sizeof(buf), "handle details: ver=%d numFds=%d numInts=%d fd0=%d\n",
                       raw[0], raw[1], raw[2], raw[3]);
        write(2, buf, len);
    }
    return 0;
}

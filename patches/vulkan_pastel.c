typedef unsigned char uint8_t;
typedef unsigned short uint16_t;
typedef unsigned int uint32_t;
typedef unsigned long uint64_t;
typedef long intptr_t;
typedef unsigned long uintptr_t;
typedef unsigned long size_t;

#define NULL ((void*)0)
#define RTLD_NOW 2
#define RTLD_GLOBAL 0x100

void* dlopen(const char* filename, int flag);
void* dlsym(void* handle, const char* symbol);
char* dlerror(void);
void* calloc(size_t nmemb, size_t size);
void free(void* ptr);
int __android_log_print(int prio, const char *tag, const char *fmt, ...);

#define ANDROID_LOG_INFO 4
#define ANDROID_LOG_ERROR 6

#define HARDWARE_MODULE_TAG 0x48574d54 // 'TMWH'
#define HARDWARE_MODULE_API_VERSION(maj, min) ((((maj) & 0xff) << 8) | ((min) & 0xff))
#define HARDWARE_DEVICE_API_VERSION(maj, min) ((((maj) & 0xff) << 8) | ((min) & 0xff))
#define HWVULKAN_HARDWARE_MODULE_ID "vulkan"
#define HWVULKAN_DEVICE_0 "0"

typedef void (*PFN_vkVoidFunction)(void);
typedef PFN_vkVoidFunction (*PFN_vkGetInstanceProcAddr)(void* instance, const char* pName);
typedef PFN_vkVoidFunction (*PFN_vkGetDeviceProcAddr)(void* device, const char* pName);
typedef int (*PFN_vkCreateInstance)(const void* pCreateInfo, const void* pAllocator, void** pInstance);
typedef int (*PFN_vkCreateDevice)(void* physicalDevice, const void* pCreateInfo, const void* pAllocator, void** pDevice);
typedef int (*PFN_vkEnumerateInstanceExtensionProperties)(const char* pLayerName, uint32_t* pPropertyCount, void* pProperties);

struct hw_module_t;
struct hw_device_t;

typedef struct hw_module_methods_t {
    int (*open)(const struct hw_module_t* module, const char* id, struct hw_device_t** device);
} hw_module_methods_t;

typedef struct hw_module_t {
    uint32_t tag;
    uint16_t module_api_version;
    uint16_t hal_api_version;
    const char *id;
    const char *name;
    const char *author;
    struct hw_module_methods_t* methods;
    void* dso;
    void* reserved[24];
} hw_module_t;

typedef struct hw_device_t {
    uint32_t tag;
    uint32_t version;
    struct hw_module_t* module;
    void* reserved[12];
    int (*close)(struct hw_device_t* device);
} hw_device_t;

typedef struct hwvulkan_module_t {
    struct hw_module_t common;
    PFN_vkGetInstanceProcAddr get_instance_proc_addr;
} hwvulkan_module_t;

typedef struct hwvulkan_device_t {
    struct hw_device_t common;
    PFN_vkEnumerateInstanceExtensionProperties enumerate_instance_extension_properties;
    PFN_vkCreateInstance create_instance;
    PFN_vkGetInstanceProcAddr get_instance_proc_addr;
} hwvulkan_device_t;

static void* g_swift_handle = NULL;
static PFN_vkGetInstanceProcAddr g_vkGetInstanceProcAddr = NULL;
static PFN_vkGetDeviceProcAddr g_vkGetDeviceProcAddr = NULL;
static PFN_vkCreateInstance g_vkCreateInstance = NULL;
static PFN_vkCreateDevice g_vkCreateDevice = NULL;
static PFN_vkEnumerateInstanceExtensionProperties g_vkEnumerateInstanceExtensionProperties = NULL;

static int my_strcmp(const char* s1, const char* s2) {
    if (!s1 || !s2) return -1;
    while (*s1 && (*s1 == *s2)) {
        s1++;
        s2++;
    }
    return *(const unsigned char*)s1 - *(const unsigned char*)s2;
}

static void ensure_swiftshader_loaded(void) {
    if (g_swift_handle) return;

    __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "Initializing SwiftShader Vulkan HAL...");

    dlopen("/system/lib64/libc++_shared.so", RTLD_NOW | RTLD_GLOBAL);
    dlopen("/vendor/lib64/libc++_shared.so", RTLD_NOW | RTLD_GLOBAL);
    dlopen("/data/vulkan/libc++_shared.so", RTLD_NOW | RTLD_GLOBAL);
    dlopen("/system/lib64/libandroid-shmem.so", RTLD_NOW | RTLD_GLOBAL);
    dlopen("/vendor/lib64/libandroid-shmem.so", RTLD_NOW | RTLD_GLOBAL);
    dlopen("/data/vulkan/libandroid-shmem.so", RTLD_NOW | RTLD_GLOBAL);

    const char* paths[] = {
        "/system/lib64/libvk_swiftshader.so",
        "/vendor/lib64/libvk_swiftshader.so",
        "/data/vulkan/libvk_swiftshader.so",
        "libvk_swiftshader.so",
        NULL
    };

    for (int i = 0; paths[i] != NULL; i++) {
        g_swift_handle = dlopen(paths[i], RTLD_NOW | RTLD_GLOBAL);
        if (g_swift_handle) {
            __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "Loaded SwiftShader backend from: %s", paths[i]);
            break;
        }
    }

    if (g_swift_handle) {
        g_vkGetInstanceProcAddr = (PFN_vkGetInstanceProcAddr)dlsym(g_swift_handle, "vkGetInstanceProcAddr");
        g_vkGetDeviceProcAddr = (PFN_vkGetDeviceProcAddr)dlsym(g_swift_handle, "vkGetDeviceProcAddr");
        g_vkCreateInstance = (PFN_vkCreateInstance)dlsym(g_swift_handle, "vkCreateInstance");
        g_vkCreateDevice = (PFN_vkCreateDevice)dlsym(g_swift_handle, "vkCreateDevice");
        g_vkEnumerateInstanceExtensionProperties = (PFN_vkEnumerateInstanceExtensionProperties)dlsym(g_swift_handle, "vkEnumerateInstanceExtensionProperties");
        __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "Resolved symbols: gipa=%p gdpa=%p createInst=%p createDev=%p enumExt=%p",
                            g_vkGetInstanceProcAddr, g_vkGetDeviceProcAddr, g_vkCreateInstance, g_vkCreateDevice, g_vkEnumerateInstanceExtensionProperties);
    } else {
        __android_log_print(ANDROID_LOG_ERROR, "VulkanPastel", "Failed to load libvk_swiftshader.so: %s", dlerror());
    }
}

static PFN_vkVoidFunction hook_vkGetDeviceProcAddr(void* device, const char* pName) {
    ensure_swiftshader_loaded();
    if (!pName) return NULL;

    // NEVER return SwiftShader's raw vkGetDeviceProcAddr!
    // Always return OUR hook so libvulkan.so routes ALL lookups through us!
    if (my_strcmp(pName, "vkGetDeviceProcAddr") == 0) {
        return (PFN_vkVoidFunction)hook_vkGetDeviceProcAddr;
    }

    // 1. Try dlsym FIRST so all exported Vulkan and extension functions are found!
    PFN_vkVoidFunction fn = NULL;
    if (g_swift_handle) {
        fn = (PFN_vkVoidFunction)dlsym(g_swift_handle, pName);
    }

    // 2. If not found in dlsym, fallback to SwiftShader's internal vkGetDeviceProcAddr
    if (!fn && g_vkGetDeviceProcAddr) {
        fn = g_vkGetDeviceProcAddr(device, pName);
    }

    if (fn) {
        __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "vkGetDeviceProcAddr(%s) -> %p", pName, fn);
    } else {
        __android_log_print(ANDROID_LOG_ERROR, "VulkanPastel", "vkGetDeviceProcAddr(%s) -> NULL", pName);
    }
    return fn;
}

static int hook_vkCreateDevice(void* physicalDevice, const void* pCreateInfo, const void* pAllocator, void** pDevice) {
    ensure_swiftshader_loaded();
    __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "hook_vkCreateDevice called (physDev=%p)", physicalDevice);
    if (g_vkCreateDevice) {
        int res = g_vkCreateDevice(physicalDevice, pCreateInfo, pAllocator, pDevice);
        __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "vkCreateDevice returned %d, dev=%p", res, pDevice ? *pDevice : NULL);
        return res;
    }
    return -3;
}

static PFN_vkVoidFunction hook_vkGetInstanceProcAddr(void* instance, const char* pName) {
    ensure_swiftshader_loaded();
    if (!pName) return NULL;

    if (my_strcmp(pName, "vkGetDeviceProcAddr") == 0) {
        return (PFN_vkVoidFunction)hook_vkGetDeviceProcAddr;
    }
    if (my_strcmp(pName, "vkCreateDevice") == 0) {
        return (PFN_vkVoidFunction)hook_vkCreateDevice;
    }

    // Try dlsym FIRST so all exported symbols are found
    PFN_vkVoidFunction fn = NULL;
    if (g_swift_handle) {
        fn = (PFN_vkVoidFunction)dlsym(g_swift_handle, pName);
    }
    if (!fn && g_vkGetInstanceProcAddr) {
        fn = g_vkGetInstanceProcAddr(instance, pName);
    }
    return fn;
}

static int hook_vkEnumerateInstanceExtensionProperties(const char* pLayerName, uint32_t* pPropertyCount, void* pProperties) {
    ensure_swiftshader_loaded();
    if (g_vkEnumerateInstanceExtensionProperties) {
        int res = g_vkEnumerateInstanceExtensionProperties(pLayerName, pPropertyCount, pProperties);
        __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "vkEnumerateInstanceExtensionProperties layer=%s count=%u ret=%d",
                            pLayerName ? pLayerName : "NULL", pPropertyCount ? *pPropertyCount : 0, res);
        return res;
    }
    if (pPropertyCount) *pPropertyCount = 0;
    return 0; // VK_SUCCESS
}

static int hook_vkCreateInstance(const void* pCreateInfo, const void* pAllocator, void** pInstance) {
    ensure_swiftshader_loaded();
    if (!pCreateInfo) {
        __android_log_print(ANDROID_LOG_ERROR, "VulkanPastel", "vkCreateInstance called with NULL pCreateInfo");
        return -1;
    }
    if (g_vkCreateInstance) {
        int res = g_vkCreateInstance(pCreateInfo, pAllocator, pInstance);
        __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "vkCreateInstance called, ret=%d instance=%p", res, pInstance ? *pInstance : NULL);
        return res;
    }
    return -1; // VK_ERROR_INITIALIZATION_FAILED
}

static int close_device(struct hw_device_t* dev) {
    if (dev) free(dev);
    return 0;
}

static int open_device(const struct hw_module_t* module, const char* id, struct hw_device_t** device) {
    ensure_swiftshader_loaded();

    hwvulkan_device_t* dev = (hwvulkan_device_t*)calloc(1, sizeof(hwvulkan_device_t));
    if (!dev) return -12; // -ENOMEM

    dev->common.tag = 0x444d4153; // HARDWARE_DEVICE_TAG
    dev->common.version = HARDWARE_DEVICE_API_VERSION(0, 1);
    dev->common.module = (struct hw_module_t*)module;
    dev->common.close = close_device;

    dev->enumerate_instance_extension_properties = hook_vkEnumerateInstanceExtensionProperties;
    dev->create_instance = hook_vkCreateInstance;
    dev->get_instance_proc_addr = hook_vkGetInstanceProcAddr;

    *device = (struct hw_device_t*)dev;
    __android_log_print(ANDROID_LOG_INFO, "VulkanPastel", "SwiftShader Vulkan HAL device opened successfully (dev=%p, enum=%p, create=%p, gipa=%p)",
                        dev, dev->enumerate_instance_extension_properties, dev->create_instance, dev->get_instance_proc_addr);
    return 0;
}

static hw_module_methods_t vulkan_module_methods = {
    .open = open_device,
};

__attribute__((visibility("default")))
hwvulkan_module_t HMI = {
    .common = {
        .tag = HARDWARE_MODULE_TAG,
        .module_api_version = HARDWARE_MODULE_API_VERSION(1, 0),
        .hal_api_version = 0,
        .id = HWVULKAN_HARDWARE_MODULE_ID,
        .name = "Google SwiftShader Vulkan HAL",
        .author = "Google SwiftShader",
        .methods = &vulkan_module_methods,
        .dso = NULL,
        .reserved = {0},
    },
    .get_instance_proc_addr = hook_vkGetInstanceProcAddr,
};

extern int printf(const char *fmt, ...);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern const char *dlerror(void);

int main() {
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    if (!handle) {
        printf("dlopen err: %s\n", dlerror());
        return 1;
    }
    unsigned int *hmi = (unsigned int *)dlsym(handle, "HMI");
    printf("HMI at %p\n", hmi);
    for (int i = 0; i < 16; i++) {
        printf("  word[%d] = 0x%08x\n", i, hmi[i]);
    }
    return 0;
}

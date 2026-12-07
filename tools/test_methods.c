extern int printf(const char *fmt, ...);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);

int main() {
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    unsigned int *hmi = (unsigned int *)dlsym(handle, "HMI");
    for (int i = 30; i < 42; i++) {
        printf("  word[%d] (offset %d) = 0x%08x\n", i, i * 4, hmi[i]);
    }
    return 0;
}

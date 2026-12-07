extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int snprintf(char *str, unsigned int size, const char *format, ...);

#define LOG(s) write(2, s, sizeof(s) - 1)

extern const char *dlerror(void);

int main(int argc, char **argv) {
    LOG("STEP 1: Starting...\n");
    void *handle = dlopen("/system/vendor/lib/hw/camera.msm8937.so", 2);
    if (!handle) {
        const char *err = dlerror();
        LOG("STEP 2: dlopen failed: ");
        if (err) {
            char buf[256];
            int len = snprintf(buf, sizeof(buf), "%s\n", err);
            write(2, buf, len);
        } else {
            LOG("unknown error\n");
        }
        return 1;
    }
    LOG("STEP 2: dlopen SUCCESS!\n");

    unsigned int *hmi = (unsigned int *)dlsym(handle, "HMI");
    if (!hmi) {
        LOG("STEP 3: dlsym(HMI) failed!\n");
        return 2;
    }
    LOG("STEP 3: dlsym(HMI) SUCCESS!\n");

    int (*get_num)(void) = (int (*)(void))hmi[32];
    LOG("STEP 4: Calling get_number_of_cameras...\n");
    int num = get_num();
    char buf[64];
    int len = snprintf(buf, sizeof(buf), "STEP 4: Cameras count = %d\n", num);
    write(2, buf, len);

    return 0;
}

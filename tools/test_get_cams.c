extern int write(int fd, const void *buf, unsigned int count);
extern void *dlopen(const char *filename, int flag);
extern void *dlsym(void *handle, const char *symbol);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern void _exit(int status);

int main() {
    void *h = dlopen("/system/vendor/lib/libmmcamera_interface.so", 2);
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "dlopen handle=%p\n", h);
    write(1, buf, len);
    if (!h) _exit(1);

    int (*get_num)(void) = (int (*)(void))dlsym(h, "get_num_of_cameras");
    len = snprintf(buf, sizeof(buf), "dlsym get_num_of_cameras=%p\n", get_num);
    write(1, buf, len);
    if (!get_num) _exit(2);

    int n = get_num();
    len = snprintf(buf, sizeof(buf), "get_num_of_cameras returned: %d\n", n);
    write(1, buf, len);
    _exit(0);
}

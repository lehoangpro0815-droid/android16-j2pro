extern int write(int fd, const void *buf, unsigned int count);
extern int open(const char *pathname, int flags, ...);
extern int ioctl(int fd, unsigned long request, ...);
extern int close(int fd);
extern int snprintf(char *str, unsigned int size, const char *format, ...);
extern void _exit(int status);

struct sensor_init_cfg_data {
    int cfgtype;
    union {
        char name[32];
        struct {
            unsigned int num_sensors;
            unsigned int first_idx;
        } sensor_info;
    } cfg;
};

int main() {
    int fd = open("/dev/v4l-subdev9", 2); // O_RDWR
    char buf[128];
    int len = snprintf(buf, sizeof(buf), "open /dev/v4l-subdev9 fd=%d\n", fd);
    write(1, buf, len);
    if (fd < 0) {
        _exit(1);
    }
    struct sensor_init_cfg_data cfg;
    for (int i=0; i<sizeof(cfg); i++) ((char*)&cfg)[i] = 0;
    cfg.cfgtype = 2; // CFG_SENSORS_DETECT / CFG_GET_SENSOR_NUM
    int rc = ioctl(fd, 0xc0bc56ca, &cfg);
    len = snprintf(buf, sizeof(buf), "ioctl 0xc0bc56ca rc=%d cfgtype=%d num_sensors=%u first_idx=%u\n",
        rc, cfg.cfgtype, cfg.cfg.sensor_info.num_sensors, cfg.cfg.sensor_info.first_idx);
    write(1, buf, len);
    close(fd);
    _exit(0);
}

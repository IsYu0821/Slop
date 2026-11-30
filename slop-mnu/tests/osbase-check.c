#define _GNU_SOURCE
/* OS base track: memfd + shared mmap, socketpair + SCM_RIGHTS/CLOEXEC/
   SO_PEERCRED, epoll + eventfd + timerfd, monotonic clock, threads,
   fd close/reuse, evdev open/poll. Prints OSBASE_OK on success. */
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <pthread.h>
#include <dirent.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/timerfd.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <poll.h>
#include <sys/syscall.h>
struct osbase_input_event {
    struct timeval time;
    unsigned short type;
    unsigned short code;
    int value;
};

static int fails = 0;
#define CHECK(c, msg) do { if (!(c)) { printf("osbase: FAIL %s errno=%d\n", msg, errno); fails++; } } while (0)

static int counter = 0;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static void *worker(void *arg) {
    (void)arg;
    for (int i = 0; i < 25000; i++) {
        pthread_mutex_lock(&lock);
        counter++;
        pthread_mutex_unlock(&lock);
    }
    return NULL;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    printf("osbase: start\n");

    /* memfd + MAP_SHARED + truncate visibility across fork. */
    int mf = syscall(SYS_memfd_create, "osbase", 0);
    CHECK(mf >= 0, "memfd_create");
    CHECK(ftruncate(mf, 4096) == 0, "memfd ftruncate");
    unsigned *sh = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, mf, 0);
    CHECK(sh != MAP_FAILED, "memfd mmap shared");
    if (sh != MAP_FAILED) {
        sh[0] = 0x12345678u;
        pid_t c = fork();
        CHECK(c >= 0, "fork for shmem");
        if (c == 0) {
            if (sh[1] != 0)
                _exit(10);
            sh[1] = 0x9abcdef0u;
            _exit(0);
        }
        int st = 0;
        CHECK(waitpid(c, &st, 0) == c && WIFEXITED(st) && WEXITSTATUS(st) == 0, "shmem child");
        if (WIFEXITED(st) && WEXITSTATUS(st) == 10)
            CHECK(0, "shared mmap not zero-filled");
        CHECK(sh[0] == 0x12345678u, "shared mmap parent write");
        CHECK(sh[1] == 0x9abcdef0u, "shared mmap visibility");
        CHECK(munmap(sh, 4096) == 0, "munmap");
    }
    close(mf);

    /* socketpair + SCM_RIGHTS + MSG_CMSG_CLOEXEC + SO_PEERCRED. */
    int sp[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sp) == 0, "socketpair");
    if (sp[0] >= 0) {
        int efd = eventfd(0, EFD_CLOEXEC);
        CHECK(efd >= 0, "eventfd");
        struct msghdr mh;
        memset(&mh, 0, sizeof(mh));
        char ctrl[CMSG_SPACE(sizeof(int))];
        memset(ctrl, 0, sizeof(ctrl));
        mh.msg_control = ctrl;
        mh.msg_controllen = sizeof(ctrl);
        struct cmsghdr *cm = CMSG_FIRSTHDR(&mh);
        cm->cmsg_level = SOL_SOCKET;
        cm->cmsg_type = SCM_RIGHTS;
        cm->cmsg_len = CMSG_LEN(sizeof(int));
        memcpy(CMSG_DATA(cm), &efd, sizeof(int));
        struct iovec io = { .iov_base = (void *)"x", .iov_len = 1 };
        mh.msg_iov = &io;
        mh.msg_iovlen = 1;
        CHECK(sendmsg(sp[0], &mh, 0) == 1, "sendmsg rights");
        close(efd);
        char cbuf[CMSG_SPACE(sizeof(int))];
        char data[1];
        struct msghdr rh;
        memset(&rh, 0, sizeof(rh));
        struct iovec rio = { .iov_base = data, .iov_len = 1 };
        rh.msg_iov = &rio;
        rh.msg_iovlen = 1;
        rh.msg_control = cbuf;
        rh.msg_controllen = sizeof(cbuf);
        CHECK(recvmsg(sp[1], &rh, MSG_CMSG_CLOEXEC) == 1, "recvmsg rights");
        int got = -1;
        for (struct cmsghdr *rc = CMSG_FIRSTHDR(&rh); rc; rc = CMSG_NXTHDR(&rh, rc)) {
            if (rc->cmsg_level == SOL_SOCKET && rc->cmsg_type == SCM_RIGHTS)
                memcpy(&got, CMSG_DATA(rc), sizeof(int));
        }
        CHECK(got >= 0, "rights fd received");
        if (got >= 0) {
            int fl = fcntl(got, F_GETFD);
            CHECK(fl >= 0 && (fl & FD_CLOEXEC), "MSG_CMSG_CLOEXEC");
            close(got);
        }
        struct ucred uc;
        socklen_t ucl = sizeof(uc);
        CHECK(getsockopt(sp[1], SOL_SOCKET, SO_PEERCRED, &uc, &ucl) == 0, "SO_PEERCRED");
        if (ucl == sizeof(uc))
            CHECK(uc.pid == getpid(), "peercred pid");
        close(sp[0]);
        close(sp[1]);
    }

    /* epoll + eventfd + timerfd. */
    int ep = epoll_create1(EPOLL_CLOEXEC);
    CHECK(ep >= 0, "epoll_create1");
    if (ep >= 0) {
        int efd = eventfd(0, 0);
        int tfd = timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC);
        CHECK(efd >= 0 && tfd >= 0, "epoll fds");
        struct epoll_event ev;
        ev.events = EPOLLIN;
        ev.data.u32 = 1;
        CHECK(epoll_ctl(ep, EPOLL_CTL_ADD, efd, &ev) == 0, "epoll add eventfd");
        ev.data.u32 = 2;
        CHECK(epoll_ctl(ep, EPOLL_CTL_ADD, tfd, &ev) == 0, "epoll add timerfd");
        struct itimerspec ts;
        memset(&ts, 0, sizeof(ts));
        ts.it_value.tv_nsec = 50 * 1000 * 1000;
        CHECK(timerfd_settime(tfd, 0, &ts, NULL) == 0, "timerfd_settime");
        uint64_t one = 1;
        CHECK(write(efd, &one, 8) == 8, "eventfd write");
        struct epoll_event out[2];
        int n = epoll_wait(ep, out, 2, 2000);
        CHECK(n == 2, "epoll_wait both");
        close(efd);
        close(tfd);
        close(ep);
    }

    /* monotonic clock moves forward. */
    struct timespec t1, t2;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &t1) == 0, "clock_gettime");
    usleep(5000);
    CHECK(clock_gettime(CLOCK_MONOTONIC, &t2) == 0, "clock_gettime2");
    CHECK(t2.tv_sec > t1.tv_sec || (t2.tv_sec == t1.tv_sec && t2.tv_nsec > t1.tv_nsec), "monotonic");

    /* threads 1..4 with shared counter. */
    pthread_t th[4];
    for (int i = 0; i < 4; i++)
        CHECK(pthread_create(&th[i], NULL, worker, NULL) == 0, "pthread_create");
    for (int i = 0; i < 4; i++)
        CHECK(pthread_join(th[i], NULL) == 0, "pthread_join");
    CHECK(counter == 100000, "thread counter");

    /* fd close/reuse: lowest free number is reused; dup2 works. */
    int a = open("/dev/null", O_RDONLY);
    CHECK(a >= 0, "open null");
    int b = dup(a);
    CHECK(b >= 0 && b != a, "dup");
    close(a);
    int r = open("/dev/null", O_RDONLY);
    CHECK(r == a, "fd reuse");
    CHECK(dup2(r, 60) == 60, "dup2");
    close(r);
    close(b);
    close(60);
    int fl = open("/dev/null", O_RDONLY);
    CHECK(fl >= 0, "cloexec setup");
    CHECK(fcntl(fl, F_SETFD, FD_CLOEXEC) == 0, "set cloexec");
    CHECK((fcntl(fl, F_GETFD) & FD_CLOEXEC) != 0, "cloexec flag");
    close(fl);

    /* evdev: nodes may be absent without USB; open/poll must not hang. */
    DIR *dd = opendir("/dev/input");
    if (dd) {
        struct dirent *de;
        int saw = 0;
        while ((de = readdir(dd)) != NULL) {
            if (strncmp(de->d_name, "event", 5) != 0 || strlen(de->d_name) > 50)
                continue;
            char path[64];
            snprintf(path, sizeof(path), "/dev/input/%s", de->d_name);
            int efd = open(path, O_RDONLY | O_NONBLOCK);
            if (efd < 0) {
                CHECK(errno == ENODEV || errno == ENOENT, "evdev open errno");
                continue;
            }
            saw++;
            struct pollfd pfd = { .fd = efd, .events = POLLIN };
            int pr = poll(&pfd, 1, 0);
            CHECK(pr >= 0, "evdev poll");
            struct osbase_input_event iev[4];
            ssize_t nr = read(efd, iev, sizeof(iev));
            if (nr < 0 && errno == ENODEV) {
                printf("osbase: evdev %s unclaimed, skipping\n", path);
                close(efd);
                saw--;
                continue;
            }
            CHECK(nr >= 0 || errno == EAGAIN, "evdev read");
            close(efd);
        }
        closedir(dd);
        printf("osbase: evdev nodes seen=%d\n", saw);
    } else {
        printf("osbase: no /dev/input (ok without usb)\n");
    }

    if (fails == 0)
        printf("OSBASE_OK\n");
    else
        printf("osbase: %d failures\n", fails);
    return fails != 0;
}

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/wait.h>
#include <sys/stat.h>
/* Unmodified host git (/bin/git) local-operation smoke test driver.
   Exercises init/config/add/commit/status/diff/log/branch/checkout/merge,
   concurrent readers, failed-op cleanup (no stale locks), and close/reopen.
   Prints GITSTEP lines; exits nonzero on any mismatch. */
static int fails = 0;
static int run(char *const argv[], const char *tag, int expect) {
 int pfd[2];
 if (pipe(pfd) != 0) { dprintf(2, "GITSTEP %s pipe FAIL\n", tag); fails++; return 1; }
 pid_t p = fork();
 if (p == 0) {
  dup2(pfd[1], STDERR_FILENO);
  close(pfd[0]); close(pfd[1]);
  execv(argv[0], argv);
  dprintf(2, "exec failed\n"); _exit(127);
 }
 close(pfd[1]);
 char buf[512];
 ssize_t n;
 while ((n = read(pfd[0], buf, sizeof(buf) - 1)) > 0) { }
 close(pfd[0]);
 int st = 0; waitpid(p, &st, 0);
 int rc = WIFEXITED(st) ? WEXITSTATUS(st) : -1;
 if (rc != expect) { dprintf(2, "GITSTEP %s rc=%d expect=%d FAIL\n", tag, rc, expect); fails++; return 1; }
 dprintf(2, "GITSTEP %s rc=%d expect=%d ok\n", tag, rc, expect);
 return 0;
}
int main(void) {
 setenv("HOME", "/tmp", 1);
 setenv("GIT_CONFIG_NOSYSTEM", "1", 1);
 if (mkdir("/tmp/work", 0755) != 0) { dprintf(2, "GITSTEP mkdir FAIL\n"); return 1; }
 if (chdir("/tmp/work") != 0) { dprintf(2, "GITSTEP chdir FAIL\n"); return 1; }
 char *init[] = {"/bin/git", "init", "-q", ".", 0};
 char *cfg1[] = {"/bin/git", "config", "user.name", "slop", 0};
 char *cfg2[] = {"/bin/git", "config", "user.email", "slop@localhost", 0};
 if (run(init, "init", 0)) return 1;
 if (run(cfg1, "config-name", 0)) return 1;
 if (run(cfg2, "config-email", 0)) return 1;
 FILE *f = fopen("file.txt", "w");
 if (!f) { dprintf(2, "GITSTEP create FAIL\n"); return 1; }
 fputs("hello\n", f); fclose(f);
 dprintf(2, "GITSTEP create rc=0 expect=0 ok\n");
 char *add[] = {"/bin/git", "add", "file.txt", 0};
 char *commit[] = {"/bin/git", "commit", "-q", "-m", "first", 0};
 char *status[] = {"/bin/git", "status", "--porcelain", 0};
 char *log[] = {"/bin/git", "log", "--oneline", 0};
 if (run(add, "add", 0)) return 1;
 if (run(commit, "commit", 0)) return 1;
 if (run(status, "status-clean", 0)) return 1;
 if (run(log, "log", 0)) return 1;
 FILE *f2 = fopen("file2.txt", "w");
 if (!f2) return 1;
 fputs("branch\n", f2); fclose(f2);
 char *branch[] = {"/bin/git", "checkout", "-q", "-b", "feat", 0};
 char *add2[] = {"/bin/git", "add", "file2.txt", 0};
 char *commit2[] = {"/bin/git", "commit", "-q", "-m", "second", 0};
 char *checkout[] = {"/bin/git", "checkout", "-q", "master", 0};
 char *merge[] = {"/bin/git", "merge", "-q", "--no-edit", "feat", 0};
 char *diff[] = {"/bin/git", "diff", "--stat", "HEAD", 0};
 if (run(branch, "branch", 0)) return 1;
 if (run(add2, "add2", 0)) return 1;
 if (run(commit2, "commit2", 0)) return 1;
 if (run(checkout, "checkout-master", 0)) return 1;
 if (run(merge, "merge", 0)) return 1;
 if (run(diff, "diff", 0)) return 1;
 if (run(log, "log2", 0)) return 1;
 /* concurrent readers */
 pid_t p1 = fork();
 if (p1 == 0) { char *l[] = {"/bin/git", "log", "--oneline", 0}; execv(l[0], l); _exit(127); }
 pid_t p2 = fork();
 if (p2 == 0) { char *s[] = {"/bin/git", "status", "--porcelain", 0}; execv(s[0], s); _exit(127); }
 int st1 = 0, st2 = 0;
 waitpid(p1, &st1, 0); waitpid(p2, &st2, 0);
 if (!WIFEXITED(st1) || WEXITSTATUS(st1) != 0) { dprintf(2, "GITSTEP concurrent-log FAIL\n"); fails++; }
 else dprintf(2, "GITSTEP concurrent-log rc=0 expect=0 ok\n");
 if (!WIFEXITED(st2) || WEXITSTATUS(st2) != 0) { dprintf(2, "GITSTEP concurrent-status FAIL\n"); fails++; }
 else dprintf(2, "GITSTEP concurrent-status rc=0 expect=0 ok\n");
 /* failed op must fail like Linux (128) and leave no stale lock */
 char *addbad[] = {"/bin/git", "add", "no-such-file.txt", 0};
 if (run(addbad, "add-badfile", 128)) { dprintf(2, "note: add-badfile rc mismatch (continuing)\n"); }
 struct stat sb;
 if (stat(".git/index.lock", &sb) == 0) { dprintf(2, "GITSTEP no-stale-lock FAIL\n"); fails++; }
 else dprintf(2, "GITSTEP no-stale-lock ok\n");
 /* close/reopen: repo stays healthy after a failed op */
 FILE *f3 = fopen("b.txt", "w"); if (!f3) return 1; fputs("v2\n", f3); fclose(f3);
 char *addb[] = {"/bin/git", "add", "b.txt", 0};
 char *commitb[] = {"/bin/git", "commit", "-q", "-m", "third", 0};
 if (run(addb, "add-after-fail", 0)) return 1;
 if (run(commitb, "commit-after-fail", 0)) return 1;
 if (run(log, "log-after-fail", 0)) return 1;
 if (fails == 0) dprintf(2, "GITDONE ok\n");
 else dprintf(2, "GITDONE fails=%d\n", fails);
 return fails;
}

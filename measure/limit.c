/* docker/test-limit.sh as one program: same data limit, same Landlock rights. */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <ftw.h>
#include <linux/landlock.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

static void die(const char *what) {
    fprintf(stderr, "limit: %s: %s\n", what, strerror(errno));
    exit(125);
}

static int drop(const char *path, const struct stat *st, int kind, struct FTW *at) {
    (void)st; (void)kind; (void)at;
    return remove(path);
}

static int has_entries(const char *path) {
    DIR *dir = opendir(path);
    if (!dir) return 0;
    int found = 0;
    for (struct dirent *e; !found && (e = readdir(dir));)
        found = strcmp(e->d_name, ".") && strcmp(e->d_name, "..");
    closedir(dir);
    return found;
}

static void allow(int rules, const char *path, __u64 rights) {
    struct landlock_path_beneath_attr rule = {.allowed_access = rights};
    rule.parent_fd = open(path, O_PATH | O_CLOEXEC);
    if (rule.parent_fd < 0) die(path);
    if (syscall(SYS_landlock_add_rule, rules, LANDLOCK_RULE_PATH_BENEATH, &rule, 0)) die("landlock_add_rule");
    close(rule.parent_fd);
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    const char *limit = getenv("GLYPH_TEST_DATA"), *base = getenv("GLYPH_TEST_TMP");
    const char *slot = getenv("NEXTEST_TEST_GLOBAL_SLOT");
    char *end;
    if (!limit || !*limit || !base || !*base) { errno = EINVAL; die("GLYPH_TEST_DATA, GLYPH_TEST_TMP"); }
    rlim_t bytes = strtoull(limit, &end, 10);
    if (*end) { errno = EINVAL; die("GLYPH_TEST_DATA"); }

    char cwd[4096], own[8192];
    if (!getcwd(cwd, sizeof cwd)) die("getcwd");
    for (char *c = cwd; *c; c++) if (*c == '/') *c = '_';
    snprintf(own, sizeof own, "%s/%s-%s", base, cwd, slot && *slot ? slot : "list");
    if (has_entries(own) && nftw(own, drop, 16, FTW_DEPTH | FTW_PHYS)) {
        snprintf(own, sizeof own, "%s/XXXXXX", base);
        if (!mkdtemp(own)) die("mkdtemp");
    }
    if (mkdir(own, 0777) && errno != EEXIST) die(own);
    if (setenv("TMPDIR", own, 1)) die("setenv");

    struct rlimit data = {bytes, bytes};
    if (setrlimit(RLIMIT_DATA, &data)) die("setrlimit");

    const __u64 file = LANDLOCK_ACCESS_FS_WRITE_FILE | LANDLOCK_ACCESS_FS_TRUNCATE;
    const __u64 dir = file | LANDLOCK_ACCESS_FS_REMOVE_DIR | LANDLOCK_ACCESS_FS_REMOVE_FILE |
        LANDLOCK_ACCESS_FS_MAKE_CHAR | LANDLOCK_ACCESS_FS_MAKE_DIR | LANDLOCK_ACCESS_FS_MAKE_REG |
        LANDLOCK_ACCESS_FS_MAKE_SOCK | LANDLOCK_ACCESS_FS_MAKE_FIFO | LANDLOCK_ACCESS_FS_MAKE_BLOCK |
        LANDLOCK_ACCESS_FS_MAKE_SYM | LANDLOCK_ACCESS_FS_REFER;
    struct landlock_ruleset_attr attr = {.handled_access_fs = dir};
    int rules = syscall(SYS_landlock_create_ruleset, &attr, sizeof attr, 0);
    if (rules < 0) die("landlock_create_ruleset");
    allow(rules, own, dir);
    allow(rules, "/dev/null", file);
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)) die("no_new_privs");
    if (syscall(SYS_landlock_restrict_self, rules, 0)) die("landlock_restrict_self");
    close(rules);
    execvp(argv[1], argv + 1);
    die(argv[1]);
}

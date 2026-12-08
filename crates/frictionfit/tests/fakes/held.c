// A file system that stopped answering, inserted into the binary
// (DYLD_INSERT_LIBRARIES): `stat` at or below a directory named `dead`
// never returns.
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int held_stat(const char *path, struct stat *answer) {
    while (strstr(path, "/dead")) pause();
    return stat(path, answer);
}

__attribute__((used, section("__DATA,__interpose"))) static struct {
    int (*held)(const char *, struct stat *);
    int (*real)(const char *, struct stat *);
} interposed = {held_stat, stat};

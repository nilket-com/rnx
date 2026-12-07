// Count actual process-image boundaries in our own child. A re-exec enters
// the legacy runtime without creating another child.
#define _GNU_SOURCE
#include <errno.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/syscall.h>
#include <sys/user.h>
#include <sys/wait.h>
#include <unistd.h>

static void fail(const char *operation) {
	perror(operation);
	exit(1);
}

static void start(const char *app, const char *entry, const char *native) {
	if (setenv("RNX_FILE_ROUTE_FD", "9", 1) || ptrace(PTRACE_TRACEME, 0, 0, 0) < 0)
		_exit(125);
	raise(SIGSTOP);
	execl(app, app, "run", native, "--budget", "1000000", entry, (char *)NULL);
	_exit(125);
}

static int handoff_memfd(pid_t child, unsigned long long address) {
	const char name[] = "rnx-project-file";
	_Static_assert(sizeof(long) * 2 == sizeof(name) - 1, "expected 64-bit trace word");
	long first = ptrace(PTRACE_PEEKDATA, child, address, 0);
	if (memcmp(&first, name, sizeof(first)) != 0) return 0;
	long second = ptrace(PTRACE_PEEKDATA, child, address + sizeof(first), 0);
	return memcmp(&second, name + sizeof(first), sizeof(second)) == 0;
}

int main(int argc, char **argv) {
	if (argc != 4) return 2;
	char entry[PATH_MAX];
	if (!realpath(argv[2], entry)) fail("resolve entry");
	pid_t child = fork();
	if (child < 0) fail("fork");
	if (!child) start(argv[1], entry, argv[3]);

	int status, signal = 0, execs = 0, captures = 0;
	if (waitpid(child, &status, 0) != child || !WIFSTOPPED(status)) fail("initial stop");
	if (ptrace(PTRACE_SETOPTIONS, child, 0,
	           PTRACE_O_TRACESYSGOOD | PTRACE_O_TRACEEXEC | PTRACE_O_EXITKILL) < 0)
		fail("trace options");
	for (;;) {
		if (ptrace(PTRACE_SYSCALL, child, 0, signal) < 0 || waitpid(child, &status, 0) != child)
			fail("trace child");
		if (!WIFSTOPPED(status)) break;
		signal = WSTOPSIG(status);
		if (signal == (SIGTRAP | 0x80)) {
			struct user_regs_struct regs;
			if (ptrace(PTRACE_GETREGS, child, 0, &regs) < 0) fail("read registers");
			if ((long)regs.rax == -ENOSYS) {
				if (regs.orig_rax == SYS_execve || regs.orig_rax == SYS_execveat) ++execs;
				if (regs.orig_rax == SYS_memfd_create && handoff_memfd(child, regs.rdi)) ++captures;
			}
			signal = 0;
		} else if (signal == SIGTRAP && (status >> 16) == PTRACE_EVENT_EXEC) {
			signal = 0;
		}
	}
	int code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
	if (execs == 2 && captures == 0 && code == 1) {
		fprintf(stderr, "execs=%d handoff-captures=%d exit=%d\n", execs, captures, code);
		return 0;
	}
	fprintf(stderr, "unexpected execs=%d handoff-captures=%d exit=%d\n", execs, captures, code);
	return 1;
}

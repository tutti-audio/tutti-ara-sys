/* Stand-in for <stddef.h>: `size_t` and `offsetof`, from clang's per-target builtin macros. */
#ifndef TUTTI_ARA_SYS_STDDEF_H
#define TUTTI_ARA_SYS_STDDEF_H
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ptrdiff_t;
#define NULL ((void *)0)
#define offsetof(type, member) __builtin_offsetof(type, member)
#endif

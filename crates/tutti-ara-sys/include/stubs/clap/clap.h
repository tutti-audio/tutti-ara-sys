/* Stand-in for CLAP's clap.h: the names ARACLAP.h takes from it. `clap_plugin_t` is opaque here (the
   bindings only ever hold a pointer to one); `CLAP_ABI` is the C calling convention, which on x86_64
   and arm64 is the one convention of every supported target. */
#ifndef TUTTI_ARA_SYS_CLAP_H
#define TUTTI_ARA_SYS_CLAP_H
#include <stdint.h>
#define CLAP_ABI
#define CLAP_CONSTEXPR
typedef struct clap_plugin clap_plugin_t;
#endif

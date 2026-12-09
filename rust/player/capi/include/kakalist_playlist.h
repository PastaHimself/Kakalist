#ifndef KAKALIST_PLAYLIST_V1_H
#define KAKALIST_PLAYLIST_V1_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
#define KAKALIST_PLAYLIST_ABI_VERSION 1u
#define KAKALIST_PLAYLIST_INPUT_MAX (4u * 1024u * 1024u)
#define KAKALIST_PLAYLIST_OUTPUT_MAX (8u * 1024u * 1024u)
typedef struct { const uint8_t *data; size_t len; } KakalistPlaylistReply;
enum { KAKALIST_OK=0,KAKALIST_ARGUMENT=1,KAKALIST_LIMIT=2,KAKALIST_INVALID_PLAYLIST=3,KAKALIST_INTERNAL=4 };
uint32_t kakalist_playlist_abi_version(void);
/* Caller retains input. Zero-init reply before use. Success transfers one read-only Rust-owned allocation.
   Error leaves an already-empty reply empty. Nonempty reply is rejected rather than overwritten/leaked.
   Do not copy a live reply, alter its fields, or mutate its storage. Free through this same library, not free(). */
uint32_t kakalist_playlist_parse_v1(const uint8_t *src,size_t size,KakalistPlaylistReply *reply);
/* Release exactly the unmodified reply from parse_v1. Clears it; calling again on the same struct is harmless. */
void kakalist_playlist_free_v1(KakalistPlaylistReply *reply);
#ifdef __cplusplus
}
#endif
#endif

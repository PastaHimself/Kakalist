#include "kakalist_playlist.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
static uint32_t u32(const uint8_t* p){return ((uint32_t)p[0]<<24)|((uint32_t)p[1]<<16)|((uint32_t)p[2]<<8)|p[3];}
static void field(const uint8_t **p,const uint8_t* end,const char *s){
    assert((size_t)(end-*p)>=4);size_t n=u32(*p);*p+=4;
    assert(n==strlen(s) && (size_t)(end-*p)>=n && !memcmp(*p,s,n)); *p+=n;
}
int main(void){
    assert(kakalist_playlist_abi_version()==KAKALIST_PLAYLIST_ABI_VERSION);
    const char *input="#EXTM3U\n#METROLIST:TITLE-ONLY\n#EXTINF:1,🌲 - 雪\ntrack.ogg\ntrack.ogg\n";
    KakalistPlaylistReply r={0};
    for(unsigned i=0;i<1000;i++){
        assert(kakalist_playlist_parse_v1((const uint8_t*)input,strlen(input),&r)==KAKALIST_OK);
        assert(r.data && r.len>=12 && r.len<=KAKALIST_PLAYLIST_OUTPUT_MAX);
        const uint8_t* p=r.data;const uint8_t* end=p+r.len;
        assert(memcmp(p,"KKM3U\x01\r\n",8)==0 && u32(p+8)==2);p+=12;
        field(&p,end,"track.ogg");assert(*p++==1);field(&p,end,"");field(&p,end,"🌲 - 雪");
        field(&p,end,"track.ogg");assert(*p++==0 && p==end);
        assert(kakalist_playlist_parse_v1(NULL,0,&r)==KAKALIST_ARGUMENT); /* live reply preserved */
        kakalist_playlist_free_v1(&r);assert(!r.data && !r.len);kakalist_playlist_free_v1(&r);
    }
    assert(kakalist_playlist_parse_v1(NULL,1,&r)==KAKALIST_ARGUMENT);
    assert(kakalist_playlist_parse_v1((const uint8_t*)"x",KAKALIST_PLAYLIST_INPUT_MAX+1u,&r)==KAKALIST_LIMIT);
    assert(kakalist_playlist_parse_v1((const uint8_t*)"a\0b",3,&r)==KAKALIST_INVALID_PLAYLIST);
    assert(!r.data && !r.len); assert(kakalist_playlist_parse_v1(NULL,0,NULL)==KAKALIST_ARGUMENT);
    assert(kakalist_playlist_parse_v1(NULL,0,&r)==KAKALIST_OK && r.len==12);kakalist_playlist_free_v1(&r);
    kakalist_playlist_free_v1(NULL);
    puts("C ABI v1 passed: 1000 native allocations, Unicode, ordering, bounds, refusal to overwrite and release.");
}

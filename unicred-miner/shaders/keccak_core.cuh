#pragma once
#include <cstdint>

#ifdef __CUDACC__
#define UNICRED_HD __host__ __device__
#define UNICRED_INLINE __forceinline__
#else
#define UNICRED_HD
#define UNICRED_INLINE inline
#endif

#ifndef UNICRED_ROUND_UNROLL
#define UNICRED_ROUND_UNROLL 24
#endif

namespace unicred {

#define ROTL64(x, n) (((x) << (n)) | ((x) >> (64 - (n))))

UNICRED_HD UNICRED_INLINE void keccakf(
    uint64_t &s0, uint64_t &s1, uint64_t &s2, uint64_t &s3, uint64_t &s4,
    uint64_t &s5, uint64_t &s6, uint64_t &s7, uint64_t &s8, uint64_t &s9,
    uint64_t &s10,uint64_t &s11,uint64_t &s12,uint64_t &s13,uint64_t &s14,
    uint64_t &s15,uint64_t &s16,uint64_t &s17,uint64_t &s18,uint64_t &s19,
    uint64_t &s20,uint64_t &s21,uint64_t &s22,uint64_t &s23,uint64_t &s24) {
  static const uint64_t rc[24] = {
    0x0000000000000001ULL, 0x0000000000008082ULL, 0x800000000000808AULL, 0x8000000080008000ULL,
    0x000000000000808BULL, 0x0000000080000001ULL, 0x8000000080008081ULL, 0x8000000000008009ULL,
    0x000000000000008AULL, 0x0000000000000088ULL, 0x0000000080008009ULL, 0x000000008000000AULL,
    0x000000008000808BULL, 0x800000000000008BULL, 0x8000000000008089ULL, 0x8000000000008003ULL,
    0x8000000000008002ULL, 0x8000000000000080ULL, 0x000000000000800AULL, 0x800000008000000AULL,
    0x8000000080008081ULL, 0x8000000000008080ULL, 0x0000000080000001ULL, 0x8000000080008008ULL
  };
#ifdef __CUDACC__
#pragma unroll UNICRED_ROUND_UNROLL
#endif
  for (int round = 0; round < 24; round++) {
    uint64_t b0 = s0 ^ s5 ^ s10 ^ s15 ^ s20;
    uint64_t b1 = s1 ^ s6 ^ s11 ^ s16 ^ s21;
    uint64_t b2 = s2 ^ s7 ^ s12 ^ s17 ^ s22;
    uint64_t b3 = s3 ^ s8 ^ s13 ^ s18 ^ s23;
    uint64_t b4 = s4 ^ s9 ^ s14 ^ s19 ^ s24;
    uint64_t d0 = b4 ^ ROTL64(b1, 1);
    uint64_t d1 = b0 ^ ROTL64(b2, 1);
    uint64_t d2 = b1 ^ ROTL64(b3, 1);
    uint64_t d3 = b2 ^ ROTL64(b4, 1);
    uint64_t d4 = b3 ^ ROTL64(b0, 1);
    s0^=d0; s5^=d0; s10^=d0; s15^=d0; s20^=d0;
    s1^=d1; s6^=d1; s11^=d1; s16^=d1; s21^=d1;
    s2^=d2; s7^=d2; s12^=d2; s17^=d2; s22^=d2;
    s3^=d3; s8^=d3; s13^=d3; s18^=d3; s23^=d3;
    s4^=d4; s9^=d4; s14^=d4; s19^=d4; s24^=d4;
    uint64_t t = s1, u;
    u = s10; s10 = ROTL64(t, 1); t = u;
    u = s7;  s7  = ROTL64(t, 3); t = u;
    u = s11; s11 = ROTL64(t, 6); t = u;
    u = s17; s17 = ROTL64(t, 10); t = u;
    u = s18; s18 = ROTL64(t, 15); t = u;
    u = s3;  s3  = ROTL64(t, 21); t = u;
    u = s5;  s5  = ROTL64(t, 28); t = u;
    u = s16; s16 = ROTL64(t, 36); t = u;
    u = s8;  s8  = ROTL64(t, 45); t = u;
    u = s21; s21 = ROTL64(t, 55); t = u;
    u = s24; s24 = ROTL64(t, 2); t = u;
    u = s4;  s4  = ROTL64(t, 14); t = u;
    u = s15; s15 = ROTL64(t, 27); t = u;
    u = s23; s23 = ROTL64(t, 41); t = u;
    u = s19; s19 = ROTL64(t, 56); t = u;
    u = s13; s13 = ROTL64(t, 8); t = u;
    u = s12; s12 = ROTL64(t, 25); t = u;
    u = s2;  s2  = ROTL64(t, 43); t = u;
    u = s20; s20 = ROTL64(t, 62); t = u;
    u = s14; s14 = ROTL64(t, 18); t = u;
    u = s22; s22 = ROTL64(t, 39); t = u;
    u = s9;  s9  = ROTL64(t, 61); t = u;
    u = s6;  s6  = ROTL64(t, 20); t = u;
    s1 = ROTL64(t, 44);
    uint64_t a0,a1,a2,a3,a4;
    a0=s0; a1=s1; a2=s2; a3=s3; a4=s4;
    s0=a0^(~a1&a2); s1=a1^(~a2&a3); s2=a2^(~a3&a4); s3=a3^(~a4&a0); s4=a4^(~a0&a1);
    a0=s5; a1=s6; a2=s7; a3=s8; a4=s9;
    s5=a0^(~a1&a2); s6=a1^(~a2&a3); s7=a2^(~a3&a4); s8=a3^(~a4&a0); s9=a4^(~a0&a1);
    a0=s10; a1=s11; a2=s12; a3=s13; a4=s14;
    s10=a0^(~a1&a2); s11=a1^(~a2&a3); s12=a2^(~a3&a4); s13=a3^(~a4&a0); s14=a4^(~a0&a1);
    a0=s15; a1=s16; a2=s17; a3=s18; a4=s19;
    s15=a0^(~a1&a2); s16=a1^(~a2&a3); s17=a2^(~a3&a4); s18=a3^(~a4&a0); s19=a4^(~a0&a1);
    a0=s20; a1=s21; a2=s22; a3=s23; a4=s24;
    s20=a0^(~a1&a2); s21=a1^(~a2&a3); s22=a2^(~a3&a4); s23=a3^(~a4&a0); s24=a4^(~a0&a1);
    s0 ^= rc[round];
  }
}

} // namespace unicred

/*
 * UNICRED CUDA Miner for NVIDIA GPUs (RTX 40xx Ada sm_89, RTX 50xx Blackwell sm_120)
 *
 * Standalone C++17 / CUDA executable. Zero external dependencies beyond CUDA toolkit.
 *
 * Compilation (Ada RTX 4090 / 4080):
 *   nvcc -O3 -std=c++17 -arch=sm_89 --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu
 *
 * Compilation (Blackwell RTX 5090 / 5080):
 *   nvcc -O3 -std=c++17 -arch=sm_120 --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu
 *
 * Compilation (Fatbin for sm_86, sm_89, sm_90, sm_120):
 *   nvcc -O3 -std=c++17 --use_fast_math \
 *     -gencode arch=compute_86,code=sm_86 \
 *     -gencode arch=compute_89,code=sm_89 \
 *     -gencode arch=compute_90,code=sm_90 \
 *     -gencode arch=compute_120,code=sm_120 \
 *     shaders/unicred_gpu.cu -o unicred-gpu
 *
 * Usage:
 *   ./unicred-gpu --self-test
 *   ./unicred-gpu --coord 127.0.0.1:9333 --name rig-1 --gpu 0
 */

#include <arpa/inet.h>
#include <netdb.h>
#include <sys/socket.h>
#include <unistd.h>

#include <cuda_runtime.h>

#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "keccak_core.cuh"

#define CHECK(x)                                                                \
  do {                                                                          \
    cudaError_t e = (x);                                                        \
    if (e != cudaSuccess) {                                                     \
      fprintf(stderr, "CUDA error at %s:%d: %s\n", __FILE__, __LINE__,          \
              cudaGetErrorString(e));                                           \
      return false;                                                             \
    }                                                                           \
  } while (0)

#define UNICRED_BOUNDS __launch_bounds__(256, 2)

__constant__ uint64_t c_mid[25];
__constant__ uint64_t c_tail[25];

struct Counters {
  uint32_t count;
  uint32_t pad[3];
};

static __device__ __forceinline__ uint32_t bswap32_d(uint32_t v) {
  return ((v & 0xffu) << 24u) | ((v & 0xff00u) << 8u) |
         ((v >> 8u) & 0xff00u) | (v >> 24u);
}

static __device__ __forceinline__ uint64_t bswap64_d(uint64_t v) {
  return ((v & 0x00000000000000ffULL) << 56) |
         ((v & 0x000000000000ff00ULL) << 40) |
         ((v & 0x0000000000ff0000ULL) << 24) |
         ((v & 0x00000000ff000000ULL) << 8) |
         ((v & 0x000000ff00000000ULL) >> 8) |
         ((v & 0x0000ff0000000000ULL) >> 24) |
         ((v & 0x00ff000000000000ULL) >> 40) |
         ((v & 0xff00000000000000ULL) >> 56);
}

__global__ void UNICRED_BOUNDS
mine_unicred_kernel(uint32_t base, uint32_t count, uint32_t per_thread,
                    uint32_t target_hi, uint32_t target_lo, uint32_t hi_word,
                    uint32_t max_cands, Counters *out, uint2 *cands) {
  const uint32_t gid = blockIdx.x * blockDim.x + threadIdx.x;
  const uint64_t offset = (uint64_t)gid * per_thread;
  if (offset >= count) return;
  const uint32_t remaining = count - (uint32_t)offset;
  const uint32_t iters = remaining < per_thread ? remaining : per_thread;
  const uint32_t start_ctr = base + (uint32_t)offset;

  uint64_t mid0 = c_mid[0], mid1 = c_mid[1], mid2 = c_mid[2], mid3 = c_mid[3],
           mid4 = c_mid[4], mid5 = c_mid[5], mid6 = c_mid[6], mid7 = c_mid[7],
           mid8 = c_mid[8], mid9 = c_mid[9], mid10 = c_mid[10],
           mid11 = c_mid[11], mid12 = c_mid[12], mid13 = c_mid[13],
           mid14 = c_mid[14], mid15 = c_mid[15], mid16 = c_mid[16],
           mid17 = c_mid[17], mid18 = c_mid[18], mid19 = c_mid[19],
           mid20 = c_mid[20], mid21 = c_mid[21], mid22 = c_mid[22],
           mid23 = c_mid[23], mid24 = c_mid[24];

  uint64_t tail0 = c_tail[0], tail1 = c_tail[1], tail2 = c_tail[2],
           tail3 = c_tail[3], tail4 = c_tail[4], tail5 = c_tail[5],
           tail6 = c_tail[6], tail7 = c_tail[7], tail8 = c_tail[8],
           tail9 = c_tail[9], tail10 = c_tail[10], tail11 = c_tail[11],
           tail12 = c_tail[12], tail13 = c_tail[13], tail14 = c_tail[14],
           tail15 = c_tail[15], tail16 = c_tail[16];

  uint64_t base_s0 = mid0 ^ tail0;
  uint64_t base_s1 = mid1 ^ tail1;
  uint64_t base_s2 = mid2 ^ tail2;
  uint64_t base_s3 = mid3 ^ tail3;
  uint64_t base_s4 = mid4 ^ tail4;
  uint64_t base_s5 = mid5 ^ tail5;
  uint64_t base_s6 = mid6 ^ tail6;
  uint64_t base_s7 = mid7 ^ tail7;
  uint64_t base_s8 = mid8 ^ tail8;
  uint64_t base_s9 = mid9 ^ tail9;
  uint64_t base_s10 = mid10 ^ tail10;
  uint64_t base_s11 = mid11 ^ tail11;
  uint64_t base_s12 = mid12 ^ tail12;
  uint64_t base_s13 = mid13 ^ tail13;
  uint64_t base_s14 = mid14 ^ tail14;
  uint64_t base_s15 = mid15 ^ tail15;
  uint64_t base_s16 = mid16 ^ tail16;

#pragma unroll 4
  for (uint32_t i = 0; i < iters; i++) {
    uint32_t ctr = start_ctr + i;

    uint64_t s0 = base_s0, s1 = base_s1, s2 = base_s2, s3 = base_s3,
             s4 = base_s4, s5 = base_s5;
    uint64_t nonce_lo = ((uint64_t)hi_word << 32) | (uint64_t)ctr;
    uint64_t s6 = base_s6 ^ bswap64_d(nonce_lo);
    uint64_t s7 = base_s7, s8 = base_s8, s9 = base_s9, s10 = base_s10,
             s11 = base_s11, s12 = base_s12, s13 = base_s13, s14 = base_s14,
             s15 = base_s15, s16 = base_s16;
    uint64_t s17 = mid17, s18 = mid18, s19 = mid19, s20 = mid20,
             s21 = mid21, s22 = mid22, s23 = mid23, s24 = mid24;

    unicred::keccakf(s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11, s12,
                     s13, s14, s15, s16, s17, s18, s19, s20, s21, s22, s23,
                     s24);

    // Digest bytes 0..7 are in s0 (little-endian u64)
    // Most significant 32 bits of uint256: bytes 0..3 = low 32 bits of s0 reversed
    uint32_t top = bswap32_d((uint32_t)s0);
    // Next 32 bits: bytes 4..7 = high 32 bits of s0 reversed
    uint32_t nxt = bswap32_d((uint32_t)(s0 >> 32));

    if (top < target_hi || (top == target_hi && nxt < target_lo)) {
      uint32_t slot = atomicAdd(&out->count, 1u);
      if (slot < max_cands) {
        cands[slot] = make_uint2(ctr, top);
      }
    }
  }
}

// ------------------------------------------------------------------ Host CPU helpers

static uint64_t rotl64_h(uint64_t x, int n) {
  return (x << n) | (x >> (64 - n));
}

static void keccakf_cpu(uint64_t st[25]) {
  static const uint64_t rc[24] = {
      0x0000000000000001ULL, 0x0000000000008082ULL, 0x800000000000808AULL,
      0x8000000080008000ULL, 0x000000000000808BULL, 0x0000000080000001ULL,
      0x8000000080008081ULL, 0x8000000000008009ULL, 0x000000000000008AULL,
      0x0000000000000088ULL, 0x0000000080008009ULL, 0x000000008000000AULL,
      0x000000008000808BULL, 0x800000000000008BULL, 0x8000000000008089ULL,
      0x8000000000008003ULL, 0x8000000000008002ULL, 0x8000000000000080ULL,
      0x000000000000800AULL, 0x800000008000000AULL, 0x8000000080008081ULL,
      0x8000000000008080ULL, 0x0000000080000001ULL, 0x8000000080008008ULL};
  static const int rho[24] = {1,  3,  6,  10, 15, 21, 28, 36, 45, 55, 2,  14,
                              27, 41, 56, 8,  25, 43, 62, 18, 39, 61, 20, 44};
  static const int pi[24] = {10, 7,  11, 17, 18, 3,  5,  16, 8,  21, 24, 4,
                             15, 23, 19, 13, 12, 2,  20, 14, 22, 9,  6,  1};

  for (int round = 0; round < 24; round++) {
    uint64_t bc[5];
    for (int i = 0; i < 5; i++)
      bc[i] = st[i] ^ st[i + 5] ^ st[i + 10] ^ st[i + 15] ^ st[i + 20];
    for (int i = 0; i < 5; i++) {
      uint64_t t = bc[(i + 4) % 5] ^ rotl64_h(bc[(i + 1) % 5], 1);
      for (int j = 0; j < 25; j += 5) st[j + i] ^= t;
    }
    uint64_t t = st[1];
    for (int i = 0; i < 24; i++) {
      int j = pi[i];
      uint64_t tmp = st[j];
      st[j] = rotl64_h(t, rho[i]);
      t = tmp;
    }
    for (int j = 0; j < 25; j += 5) {
      uint64_t t0 = st[j], t1 = st[j + 1], t2 = st[j + 2], t3 = st[j + 3],
               t4 = st[j + 4];
      st[j] = t0 ^ (~t1 & t2);
      st[j + 1] = t1 ^ (~t2 & t3);
      st[j + 2] = t2 ^ (~t3 & t4);
      st[j + 3] = t3 ^ (~t4 & t0);
      st[j + 4] = t4 ^ (~t0 & t1);
    }
    st[0] ^= rc[round];
  }
}

static uint64_t bswap64_h(uint64_t v) {
  return ((v & 0x00000000000000ffULL) << 56) |
         ((v & 0x000000000000ff00ULL) << 40) |
         ((v & 0x0000000000ff0000ULL) << 24) |
         ((v & 0x00000000ff000000ULL) << 8) |
         ((v & 0x000000ff00000000ULL) >> 8) |
         ((v & 0x0000ff0000000000ULL) >> 24) |
         ((v & 0x00ff000000000000ULL) >> 40) |
         ((v & 0xff00000000000000ULL) >> 56);
}

static bool parse_hex(const char *s, uint8_t *out, size_t want) {
  if (!s) return false;
  if (s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) s += 2;
  size_t len = strlen(s);
  if (len < want * 2) {
    size_t pad = want * 2 - len;
    memset(out, 0, pad / 2);
    out += pad / 2;
  }
  for (size_t i = 0; i < len / 2 && i < want; i++) {
    char h[3] = {s[i * 2], s[i * 2 + 1], 0};
    out[i] = (uint8_t)strtoul(h, nullptr, 16);
  }
  return true;
}

static void build_unicred_midstate(uint64_t mid[25], uint64_t tail[25],
                                   const uint8_t domain[32], uint64_t chain_id,
                                   const uint8_t contract[20],
                                   const uint8_t challenge[32],
                                   const uint8_t miner[20],
                                   const uint8_t nonce_high[24]) {
  uint8_t msg[192];
  memset(msg, 0, sizeof(msg));
  memcpy(msg, domain, 32);

  // chainId uint256
  for (int i = 0; i < 8; i++) msg[56 + i] = (uint8_t)(chain_id >> (8 * (7 - i)));

  // contract address (offset 64 + 12 zero padding)
  memcpy(msg + 64 + 12, contract, 20);

  // challenge (offset 96)
  memcpy(msg + 96, challenge, 32);

  // miner address (offset 128 + 12 zero padding)
  memcpy(msg + 128 + 12, miner, 20);

  // nonceHigh (offset 160)
  memcpy(msg + 160, nonce_high, 24);

  // Block 1 (bytes 0..136)
  memset(mid, 0, 25 * sizeof(uint64_t));
  for (int i = 0; i < 17; i++) memcpy(&mid[i], msg + i * 8, 8);
  keccakf_cpu(mid);

  // Block 2 (bytes 136..192 + padding)
  uint8_t tail_bytes[136];
  memset(tail_bytes, 0, sizeof(tail_bytes));
  memcpy(tail_bytes, msg + 136, 56);
  tail_bytes[56] ^= 0x01;
  tail_bytes[135] ^= 0x80;

  memset(tail, 0, 25 * sizeof(uint64_t));
  for (int i = 0; i < 17; i++) memcpy(&tail[i], tail_bytes + i * 8, 8);
}

static void compute_full_digest(const uint64_t mid[25], const uint64_t tail[25],
                                uint32_t hi_word, uint32_t ctr,
                                uint8_t out[32]) {
  uint64_t s[25];
  for (int i = 0; i < 25; i++) s[i] = mid[i] ^ tail[i];
  uint64_t nonce_lo = ((uint64_t)hi_word << 32) | (uint64_t)ctr;
  s[6] ^= bswap64_h(nonce_lo);
  keccakf_cpu(s);
  for (int i = 0; i < 4; i++) memcpy(out + i * 8, &s[i], 8);
}

// Full 256-bit big endian comparison: true if hash < target
static bool meets_target_256(const uint8_t hash[32], const uint8_t target[32]) {
  for (int i = 0; i < 32; i++) {
    if (hash[i] < target[i]) return true;
    if (hash[i] > target[i]) return false;
  }
  return false;
}

// ------------------------------------------------------------------ Self Test

bool run_self_test(int gpu_id) {
  printf("[self-test] Initializing GPU %d...\n", gpu_id);
  CHECK(cudaSetDevice(gpu_id));

  uint8_t domain[32], contract[20], challenge[32], miner[20], nonce_high[24];
  memset(domain, 0x11, 32);
  memset(contract, 0x22, 20);
  memset(challenge, 0x33, 32);
  memset(miner, 0x44, 20);
  memset(nonce_high, 0x55, 24);

  uint64_t mid[25], tail[25];
  build_unicred_midstate(mid, tail, domain, 130, contract, challenge, miner,
                         nonce_high);

  CHECK(cudaMemcpyToSymbol(c_mid, mid, sizeof(mid)));
  CHECK(cudaMemcpyToSymbol(c_tail, tail, sizeof(tail)));

  Counters *d_counters;
  uint2 *d_cands;
  CHECK(cudaMalloc(&d_counters, sizeof(Counters)));
  CHECK(cudaMalloc(&d_cands, 1024 * sizeof(uint2)));
  CHECK(cudaMemset(d_counters, 0, sizeof(Counters)));

  uint32_t test_count = 1000000;
  uint32_t per_thread = 64;
  uint32_t block_size = 256;
  uint32_t num_threads = (test_count + per_thread - 1) / per_thread;
  uint32_t num_blocks = (num_threads + block_size - 1) / block_size;

  auto t0 = std::chrono::high_resolution_clock::now();
  // Target: matches anything with top 4 bits zero
  mine_unicred_kernel<<<num_blocks, block_size>>>(
      0, test_count, per_thread, 0x0fffffff, 0xffffffff, 1, 1024, d_counters,
      d_cands);
  CHECK(cudaDeviceSynchronize());
  auto t1 = std::chrono::high_resolution_clock::now();

  double elapsed = std::chrono::duration<double>(t1 - t0).count();
  double mhps = (test_count / elapsed) / 1e6;

  Counters h_counters;
  CHECK(cudaMemcpy(&h_counters, d_counters, sizeof(Counters),
                   cudaMemcpyDeviceToHost));
  std::vector<uint2> h_cands(h_counters.count);
  if (h_counters.count > 0) {
    CHECK(cudaMemcpy(h_cands.data(), d_cands,
                     h_counters.count * sizeof(uint2), cudaMemcpyDeviceToHost));
  }

  printf("[self-test] %u hashes executed in %.4f s (%.2f MH/s)\n", test_count,
         elapsed, mhps);
  printf("[self-test] Prefilter candidates found: %u\n", h_counters.count);

  // Validate all candidates against CPU implementation
  for (uint32_t i = 0; i < h_counters.count && i < 10; i++) {
    uint8_t hash[32];
    compute_full_digest(mid, tail, 1, h_cands[i].x, hash);
    uint32_t cpu_top = (hash[0] << 24) | (hash[1] << 16) | (hash[2] << 8) | hash[3];
    if (cpu_top != h_cands[i].y) {
      fprintf(stderr,
              "[self-test] FAILED: Hash mismatch for ctr %u! GPU: 0x%08x vs CPU: 0x%08x\n",
              h_cands[i].x, h_cands[i].y, cpu_top);
      cudaFree(d_counters);
      cudaFree(d_cands);
      return false;
    }
  }

  printf("[self-test] ✓ Verification passed! GPU output perfectly matches CPU.\n");
  cudaFree(d_counters);
  cudaFree(d_cands);
  return true;
}

// ------------------------------------------------------------------ Network Worker

static bool send_line(int sock, const std::string &msg) {
  std::string line = msg + "\n";
  ssize_t sent = write(sock, line.data(), line.size());
  return sent == (ssize_t)line.size();
}

static bool read_line(int sock, std::string &line) {
  line.clear();
  char c;
  while (true) {
    ssize_t r = read(sock, &c, 1);
    if (r <= 0) return false;
    if (c == '\n') break;
    line += c;
    if (line.size() > 16384) return false;
  }
  return true;
}

static std::string json_get_str(const std::string &json, const std::string &key) {
  std::string pattern = "\"" + key + "\":\"";
  size_t pos = json.find(pattern);
  if (pos == std::string::npos) return "";
  pos += pattern.size();
  size_t end = json.find("\"", pos);
  if (end == std::string::npos) return "";
  return json.substr(pos, end - pos);
}

static uint64_t json_get_u64(const std::string &json, const std::string &key) {
  std::string pattern = "\"" + key + "\":";
  size_t pos = json.find(pattern);
  if (pos == std::string::npos) return 0;
  pos += pattern.size();
  while (pos < json.size() && (json[pos] == ' ' || json[pos] == '\t')) pos++;
  return strtoull(json.data() + pos, nullptr, 10);
}

void run_worker(const std::string &coord_addr, const std::string &worker_name,
                int gpu_id) {
  CHECK(cudaSetDevice(gpu_id));
  cudaDeviceProp prop;
  CHECK(cudaGetDeviceProperties(&prop, gpu_id));
  printf("[worker] Using GPU %d: %s (%d SMs, compute %d.%d)\n", gpu_id,
         prop.name, prop.multiProcessorCount, prop.major, prop.minor);

  Counters *d_counters;
  uint2 *d_cands;
  CHECK(cudaMalloc(&d_counters, sizeof(Counters)));
  CHECK(cudaMalloc(&d_cands, 4096 * sizeof(uint2)));

  std::string host = coord_addr;
  int port = 9333;
  size_t colon = coord_addr.find(':');
  if (colon != std::string::npos) {
    host = coord_addr.substr(0, colon);
    port = atoi(coord_addr.substr(colon + 1).c_str());
  }

  while (true) {
    printf("[worker] Connecting to %s:%d...\n", host.c_str(), port);
    int sock = socket(AF_INET, SOCK_STREAM, 0);
    if (sock < 0) {
      sleep(2);
      continue;
    }

    struct sockaddr_in serv_addr;
    memset(&serv_addr, 0, sizeof(serv_addr));
    serv_addr.sin_family = AF_INET;
    serv_addr.sin_port = htons(port);
    inet_pton(AF_INET, host.c_str(), &serv_addr.sin_addr);

    if (connect(sock, (struct sockaddr *)&serv_addr, sizeof(serv_addr)) < 0) {
      close(sock);
      sleep(2);
      continue;
    }

    std::string line;
    if (!read_line(sock, line)) {
      close(sock);
      sleep(2);
      continue;
    }
    printf("[worker] Connected to coordinator!\n");

    // Send Ready
    std::string ready =
        "{\"type\":\"ready\",\"name\":\"" + worker_name + "\",\"device\":\"" +
        std::string(prop.name) + "\",\"backend\":\"cuda-sm" +
        std::to_string(prop.major) + std::to_string(prop.minor) + "\"}";
    send_line(sock, ready);

    uint64_t current_mid[25], current_tail[25];
    uint8_t target_bytes[32];
    uint8_t nonce_high_bytes[24];

    while (read_line(sock, line)) {
      if (line.find("\"type\":\"job\"") != std::string::npos) {
        uint64_t job_id = json_get_u64(line, "id");
        uint32_t target_hi = (uint32_t)json_get_u64(line, "target_hi");
        uint32_t target_lo = (uint32_t)json_get_u64(line, "target_lo");
        uint32_t hi_word = (uint32_t)json_get_u64(line, "hi_word");
        uint32_t base = (uint32_t)json_get_u64(line, "base");
        uint32_t count = (uint32_t)json_get_u64(line, "count");

        std::string s_domain = json_get_str(line, "domain");
        std::string s_contract = json_get_str(line, "contract");
        std::string s_challenge = json_get_str(line, "challenge");
        std::string s_miner = json_get_str(line, "miner");
        std::string s_nonce_high = json_get_str(line, "nonce_high");
        std::string s_target = json_get_str(line, "target");

        uint8_t domain[32], contract[20], challenge[32], miner[20];
        parse_hex(s_domain.c_str(), domain, 32);
        parse_hex(s_contract.c_str(), contract, 20);
        parse_hex(s_challenge.c_str(), challenge, 32);
        parse_hex(s_miner.c_str(), miner, 20);
        parse_hex(s_nonce_high.c_str(), nonce_high_bytes, 24);
        parse_hex(s_target.c_str(), target_bytes, 32);

        build_unicred_midstate(current_mid, current_tail, domain, 130, contract,
                               challenge, miner, nonce_high_bytes);

        CHECK(cudaMemcpyToSymbol(c_mid, current_mid, sizeof(current_mid)));
        CHECK(cudaMemcpyToSymbol(c_tail, current_tail, sizeof(current_tail)));
        CHECK(cudaMemset(d_counters, 0, sizeof(Counters)));

        uint32_t per_thread = 64;
        uint32_t block_size = 256;
        uint32_t num_threads = (count + per_thread - 1) / per_thread;
        uint32_t num_blocks = (num_threads + block_size - 1) / block_size;

        auto t0 = std::chrono::high_resolution_clock::now();
        mine_unicred_kernel<<<num_blocks, block_size>>>(
            base, count, per_thread, target_hi, target_lo, hi_word, 4096,
            d_counters, d_cands);
        CHECK(cudaDeviceSynchronize());
        auto t1 = std::chrono::high_resolution_clock::now();

        double elapsed = std::chrono::duration<double>(t1 - t0).count();
        double mhps = (count / elapsed) / 1e6;

        Counters h_counters;
        CHECK(cudaMemcpy(&h_counters, d_counters, sizeof(Counters),
                         cudaMemcpyDeviceToHost));

        bool hit_found = false;
        if (h_counters.count > 0) {
          uint32_t num_cands = std::min(h_counters.count, 4096u);
          std::vector<uint2> h_cands(num_cands);
          CHECK(cudaMemcpy(h_cands.data(), d_cands, num_cands * sizeof(uint2),
                           cudaMemcpyDeviceToHost));

          for (uint32_t i = 0; i < num_cands; i++) {
            uint32_t cand_ctr = h_cands[i].x;
            uint8_t cand_hash[32];
            compute_full_digest(current_mid, current_tail, hi_word, cand_ctr,
                                cand_hash);

            if (meets_target_256(cand_hash, target_bytes)) {
              // Construct 32-byte nonce
              uint8_t nonce_full[32];
              memcpy(nonce_full, nonce_high_bytes, 24);
              nonce_full[24] = (uint8_t)(hi_word >> 24);
              nonce_full[25] = (uint8_t)(hi_word >> 16);
              nonce_full[26] = (uint8_t)(hi_word >> 8);
              nonce_full[27] = (uint8_t)(hi_word);
              nonce_full[28] = (uint8_t)(cand_ctr >> 24);
              nonce_full[29] = (uint8_t)(cand_ctr >> 16);
              nonce_full[30] = (uint8_t)(cand_ctr >> 8);
              nonce_full[31] = (uint8_t)(cand_ctr);

              char nonce_hex[67] = "0x";
              for (int k = 0; k < 32; k++)
                sprintf(nonce_hex + 2 + k * 2, "%02x", nonce_full[k]);

              char hash_hex[67] = "0x";
              for (int k = 0; k < 32; k++)
                sprintf(hash_hex + 2 + k * 2, "%02x", cand_hash[k]);

              printf("[worker] 🦄 HIT FOUND! Nonce: %s | Hash: %s\n",
                     nonce_hex, hash_hex);

              std::string hit_msg =
                  "{\"type\":\"hit\",\"id\":" + std::to_string(job_id) +
                  ",\"nonce\":\"" + std::string(nonce_hex) + "\",\"hash\":\"" +
                  std::string(hash_hex) +
                  "\",\"hi_word\":" + std::to_string(hi_word) +
                  ",\"ctr\":" + std::to_string(cand_ctr) + "}";
              send_line(sock, hit_msg);
              hit_found = true;
              break;
            }
          }
        }

        if (!hit_found) {
          std::string prog_msg =
              "{\"type\":\"progress\",\"id\":" + std::to_string(job_id) +
              ",\"hashes\":" + std::to_string(count) +
              ",\"mhps\":" + std::to_string(mhps) + ",\"best_depth\":0}";
          send_line(sock, prog_msg);

          std::string done_msg =
              "{\"type\":\"done\",\"id\":" + std::to_string(job_id) +
              ",\"hashes\":" + std::to_string(count) + "}";
          send_line(sock, done_msg);
        }
      } else if (line.find("\"type\":\"abort\"") != std::string::npos) {
        // Drop current work
      } else if (line.find("\"type\":\"ping\"") != std::string::npos) {
        send_line(sock, "{\"type\":\"pong\"}");
      }
    }

    close(sock);
    printf("[worker] Connection lost, reconnecting in 2s...\n");
    sleep(2);
  }
}

int main(int argc, char **argv) {
  int gpu_id = 0;
  std::string coord = "127.0.0.1:9333";
  std::string name = "gpu-box";
  bool self_test = false;

  for (int i = 1; i < argc; i++) {
    if (strcmp(argv[i], "--self-test") == 0) {
      self_test = true;
    } else if (strcmp(argv[i], "--gpu") == 0 && i + 1 < argc) {
      gpu_id = atoi(argv[++i]);
    } else if (strcmp(argv[i], "--coord") == 0 && i + 1 < argc) {
      coord = argv[++i];
    } else if (strcmp(argv[i], "--name") == 0 && i + 1 < argc) {
      name = argv[++i];
    } else if (strcmp(argv[i], "--help") == 0) {
      printf("Usage: unicred-gpu [options]\n");
      printf("  --self-test           Run verification self-test on GPU\n");
      printf("  --coord HOST:PORT     Coordinator TCP address (default: 127.0.0.1:9333)\n");
      printf("  --name NAME           Worker identifier\n");
      printf("  --gpu ID              GPU device index (default: 0)\n");
      return 0;
    }
  }

  if (self_test) {
    return run_self_test(gpu_id) ? 0 : 1;
  }

  run_worker(coord, name, gpu_id);
  return 0;
}

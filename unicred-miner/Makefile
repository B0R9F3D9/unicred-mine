.PHONY: all release debug test clean gpu

NVCC ?= nvcc
NVCC_FLAGS ?= -O3 -std=c++17 --use_fast_math

# Architectures:
# sm_89 : Ada Lovelace (RTX 4080, RTX 4090, L40S)
# sm_120: Blackwell (RTX 5080, RTX 5090)
# sm_86 : Ampere (RTX 3080, RTX 3090)
# sm_90 : Hopper (H100, H200)
GENCODE ?= -gencode arch=compute_89,code=sm_89 \
           -gencode arch=compute_120,code=sm_120 \
           -gencode arch=compute_86,code=sm_86 \
           -gencode arch=compute_90,code=sm_90

all: release

release:
	cargo build --release

debug:
	cargo build

test:
	cargo test

gpu:
	$(NVCC) $(NVCC_FLAGS) $(GENCODE) shaders/unicred_gpu.cu -o unicred-gpu

gpu-ada:
	$(NVCC) $(NVCC_FLAGS) -arch=sm_89 shaders/unicred_gpu.cu -o unicred-gpu

gpu-blackwell:
	$(NVCC) $(NVCC_FLAGS) -arch=sm_120 shaders/unicred_gpu.cu -o unicred-gpu

clean:
	cargo clean
	rm -f unicred-gpu

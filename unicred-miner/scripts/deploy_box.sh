#!/usr/bin/env bash
# Deploy and run UNICRED CUDA worker on a remote GPU server (Vast.ai, RunPod, etc.)
# Usage:
#   COORD="127.0.0.1:9333" NAME="vast-4090" ./deploy_box.sh
set -euo pipefail

COORD="${COORD:-127.0.0.1:9333}"
NAME="${NAME:-$(hostname)}"
GPU="${GPU:-all}"
WORKDIR="${WORKDIR:-$(pwd)}"

echo "=== UNICRED GPU Worker Deployment ==="
echo "[box] Host: $NAME | Coordinator: $COORD | GPU: $GPU"

# Ensure CUDA paths are exported
export PATH="/usr/local/cuda-13.0/bin:/usr/local/cuda-12.9/bin:/usr/local/cuda-12.8/bin:/usr/local/cuda-12.4/bin:/usr/local/cuda-12.0/bin:/usr/local/cuda/bin:$PATH"

if ! command -v nvcc >/dev/null 2>&1; then
    echo "[box] Error: nvcc not found! Please ensure CUDA toolkit is installed." >&2
    exit 1
fi

echo "[box] Found nvcc: $(nvcc --version | tail -n 1)"

cd "$WORKDIR"

# Compile CUDA binary if not already compiled or if source is newer
if [ ! -f "unicred-gpu" ] || [ "shaders/unicred_gpu.cu" -nt "unicred-gpu" ]; then
    echo "[box] Compiling unicred-gpu..."
    # Try fatbin (Ada sm_89, Blackwell sm_120, Ampere sm_86, Hopper sm_90)
    if nvcc -O3 -std=c++17 \
        -gencode arch=compute_89,code=sm_89 \
        -gencode arch=compute_120,code=sm_120 \
        -gencode arch=compute_86,code=sm_86 \
        -gencode arch=compute_90,code=sm_90 \
        --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu 2>/dev/null; then
        echo "[box] Fatbin compilation successful!"
    else
        echo "[box] Fatbin failed, compiling for detected GPU architecture..."
        nvcc -O3 -std=c++17 --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu
        echo "[box] Standard compilation successful!"
    fi
    chmod +x unicred-gpu
fi

# Run self-test
echo "[box] Running quick GPU self-test..."
./unicred-gpu --self-test

# Kill any previous miner instances
pkill -f unicred-gpu 2>/dev/null || true
sleep 0.5

# Detect number of GPUs
NGPU=$(nvidia-smi -L 2>/dev/null | wc -l | tr -d ' ')
NGPU=${NGPU:-1}
if [ "$NGPU" -lt 1 ]; then NGPU=1; fi

if [ "$GPU" != "all" ]; then
    gpus="$GPU"
else
    gpus=$(seq 0 $((NGPU - 1)))
fi

echo "[box] Starting worker processes on $NGPU GPU(s)..."
for g in $gpus; do
    WORKER_NAME="$NAME-g$g"
    LOGFILE="worker-$g.log"
    echo "[box] Launching GPU $g ($WORKER_NAME) -> $LOGFILE"
    nohup ./unicred-gpu --coord "$COORD" --name "$WORKER_NAME" --gpu "$g" > "$LOGFILE" 2>&1 &
done

echo "[box] All workers running in background!"
echo "[box] Check logs with: tail -f worker-0.log"

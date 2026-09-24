# UNICRED — Distributed GPU Mining Cluster for Unichain

[![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange.svg)](https://www.rust-lang.org/)
[![CUDA](https://img.shields.io/badge/CUDA-12.0%2B-green.svg)](https://developer.nvidia.com/cuda-toolkit)
[![Network](https://img.shields.io/badge/Network-Unichain%20Mainnet%20(130)-blue.svg)](https://mainnet.unichain.org)
[![NFT](https://img.shields.io/badge/NFT%20Supply-4%2C444-purple.svg)](https://unicred.fun/)

Высокопроизводительный распределенный кластерный майнер для коллекции **UNICRED NFT** на **Unichain Mainnet** (Chain ID: `130`).

Архитектура системы построена по модели **Master-Workers (Координатор — Воркеры)** и оптимизирована для масштабирования на десятках арендованных серверов с видеокартами **NVIDIA RTX 40xx (Ada Lovelace, sm_89)** и **RTX 50xx (Blackwell, sm_120)**.

---

## Структура репозитория

- **[`unicred-miner/`](unicred-miner/)** — основной production-майнер для проекта UNICRED:
  - **Rust Coordinator**: управление кластером, опрос RPC Unichain, автоматический расчет диапазонов nonces, локальная подпись и отправка EIP-1559 транзакций.
  - **CUDA Worker (`unicred_gpu.cu`)**: автономный C++17/CUDA майнер для RTX 4090/5090 с 192-байтным 2-block Keccak midstate.
  - **SSH Cluster Supervisor (`cluster_ssh.py`)**: автоматическое поднятие reverse SSH-туннелей и деплой воркеров на арендованные серверы по списку из `servers.txt`.
- **`vendor/`** — скачанный офлайн-бандл фронтенда и ассетов с сайта [unicred.fun](https://unicred.fun/) (исключен из git для экономии места).

---

## Безопасность и архитектура

1. **Zero-Trust GPU Workers (Защита кошелька)**:
   - Приватный ключ / seed-фраза **НИКОГДА** не покидают ваш локальный ПК.
   - Удаленные GPU-серверы получают только открытые параметры текущего блока (хеш, сложность, адрес контракта) и возвращают выигрышный nonce.
2. **Reverse SSH Tunneling**:
   - Связь воркеров с координатором идет через защищенные SSH reverse-туннели (`ssh -R 9333:127.0.0.1:9333`).
   - Не требуется открывать порты наружу, иметь статический IP или настраивать VPN.
3. **Автоматическая остановка после минта**:
   - Как только один из серверов находит решение, координатор моментально отменяет устаревшие задачи, проверяет nonce через staticCall, отправляет транзакцию, дожидается подтверждения блока, выводит полученный `UNICRED #ID` и завершает работу кластера.
4. **Криптографическая точность**:
   - Реализована точная двухблочная раскладка 192-байтного преимейджа с предрасчетом `midstate` блока 1.
   - Совпадение хешей подтверждено тестами против функции `nft.digestOf` на живом Unichain Mainnet:
     ```
     On-chain digest: 0x3e78cd7a15c956ddca59847a69956da73bd62ab5dae0851f37fbc508c9d47fbc
     Local digest   : 0x3e78cd7a15c956ddca59847a69956da73bd62ab5dae0851f37fbc508c9d47fbc
     ✓ MATCH CONFIRMED! Cryptographic implementation is 100% accurate.
     ```

---

## Быстрый старт

### 1. Сборка координатора на локальном ПК

```bash
cd unicred-miner
cargo build --release
```

### 2. Настройка окружения

Создайте локальный файл `.env`:
```bash
cp .env.example .env
```
Укажите параметры:
```env
UNICRED_MINER=0xYourWalletAddressHere
UNICRED_KEY=0xYourPrivateKeyHere   # Оставьте пустым для DRY-RUN режима
```

### 3. Проверка статуса сети

```bash
./target/release/unicred-miner status
```

Выведет текущий прогресс минта, цену, блок и сложность:
```text
==================================================
  UNICRED on Unichain (Chain ID: 130)
==================================================
Total Minted  : 970 / 4,444
Current Block : 59495598
Difficulty    : 47.40 bits
Price         : 0.006 ETH
==================================================
```

### 4. Запуск координатора

```bash
./target/release/unicred-miner coord
```
Координатор слушает порт `127.0.0.1:9333` и ожидает подключения GPU-воркеров.

### 5. Запуск кластера серверов (Vast.ai, RunPod и др.)

Создайте `servers.txt` со списком ваших арендованных серверов:
```text
root@194.87.12.34:22 -i ~/.ssh/vast_id_rsa
root@109.205.45.67:12345 -i ~/.ssh/runpod_key
```

Запустите супервизор:
```bash
python3 scripts/cluster_ssh.py start
```

Супервизор автоматически:
1. Пробросит SSH reverse-туннели.
2. Скопирует CUDA-исходники на каждый сервер.
3. Скомпилирует `unicred-gpu` под видеокарты сервера (`nvcc -O3 --use_fast_math`).
4. Запустит майнинг на всех доступных GPU.

Для остановки всех удаленных воркеров и туннелей:
```bash
python3 scripts/cluster_ssh.py stop
```

---

## Лицензия

MIT / Apache 2.0.

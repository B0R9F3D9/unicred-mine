# UNICRED Cluster Miner (Unichain)

Высокопроизводительный распределенный майнер для коллекции **UNICRED NFT** (Unichain Mainnet, Chain ID: `130`, общее количество: 4,444 шт.) с архитектурой **Master-Workers (Координатор — Воркеры)**.

Разработан специально для аренды десятков GPU-серверов с видеокартами **NVIDIA RTX 40xx (Ada Lovelace, sm_89)** и **RTX 50xx (Blackwell, sm_120)**.

---

## Ключевые особенности и безопасность

1. **Zero-Trust GPU Workers (Безопасность кошелька)**:
   - Приватный ключ / seed-фраза находятся **СТРОГО на вашем локальном ПК**.
   - На удаленные арендованные GPU-серверы ключи **НЕ передаются ни в каком виде**.
   - Воркеры получают только публичные параметры (хеш блока, адрес контракта, диапазон nonce) и вычисляют хеши.
2. **Reverse SSH Tunneling**:
   - Связь между серверами и координатором происходит через SSH reverse port-forwarding (`ssh -R 9333:127.0.0.1:9333`).
   - Вам **не нужно** открывать порты наружу на домашнем роутере, иметь белый статический IP или настраивать VPN.
3. **Автоматическая остановка после минта**:
   - При нахождении выигрышного nonce координатор проверяет решение, подписывает и отправляет EIP-1559 транзакцию `mine()`, дожидается подтверждения блока, выводит номер полученного NFT (`UNICRED #ID`) и **автоматически останавливает кластер**.
4. **Криптографическая точность (192-байт 2-Block Keccak)**:
   - Преимейдж контракта составляет 192 байта: `abi.encode(DOMAIN, chainId, contract, challenge, miner, nonce)`.
   - Первый блок (байты 0..135) поглощается 1 раз в `midstate`. На GPU выполняется только вторая Keccak-перестановка, обеспечивая максимальный хешрейт.
   - 100% совпадение с контрактом подтверждено тестами на живом Unichain Mainnet.

---

## Структура репозитория

```
unicred-miner/
├── Cargo.toml                  # Конфигурация Rust (alloy, reqwest, serde)
├── Makefile                    # Сборка координатора и CUDA-майнера
├── .env.example                # Шаблон переменных окружения
├── servers.txt.example         # Пример списка арендованных серверов
├── abi/
│   ├── UNICRED.json            # ABI контракта коллекции UNICRED
│   └── Token.json              # ABI токена $CRED
├── shaders/
│   ├── unicred_gpu.cu          # Автономный C++17/CUDA майнер для RTX 40xx/50xx
│   └── keccak_core.cuh         # 64-битные unrolled примитивы Keccak-f[1600]
├── scripts/
│   ├── deploy_box.sh           # Скрипт сборки и запуска на удаленном GPU сервере
│   ├── cluster_ssh.py          # Автоматический SSH supervisor для десятков серверов
│   └── test_digest.py          # Валидатор соответствия хешей с живым контрактом
└── src/
    ├── main.rs                 # CLI: coord, worker, status, test-vector, bench
    ├── config.rs               # Параметры сети Unichain и контрактов
    ├── rpc.rs                  # JSON-RPC клиент с fallback
    ├── codec.rs                # Calldata кодирование и ABI декодирование
    ├── api.rs                  # Запросы состояния (state, priceOf, getBlock)
    ├── work.rs                 # 192-байт preimage, midstate, CPU Keccak
    ├── protocol.rs             # JSON-Lines протокол TCP
    ├── coord.rs                # Координатор кластера (остановка после минта)
    ├── submit.rs               # EIP-1559 подпись и отправка транзакции
    └── worker.rs               # CPU-клиент для локального тестирования
```

---

## Быстрый старт

### 1. Настройка на локальном ПК

Скопируйте шаблон конфигурации:
```bash
cp .env.example .env
```

Отредактируйте `.env`:
```env
# Ваш адрес для получения заминченных NFT
UNICRED_MINER=0xYourAddressHere

# Приватный ключ для автоматической отправки (64 hex-символа)
# Оставьте пустым для DRY-RUN режима без отправки транзакций
UNICRED_KEY=0xYourPrivateKeyHere

# RPC Unichain (можно оставить по умолчанию)
UNICRED_RPC=https://mainnet.unichain.org,https://unichain-rpc.publicnode.com,https://unichain.drpc.org
```

Соберите бинарник координатора:
```bash
cargo build --release
```

Проверьте текущую сложность и раунд в сети:
```bash
./target/release/unicred-miner status
```

Проверьте соответствие криптографии живому смарт-контракту:
```bash
./target/release/unicred-miner test-vector
```

---

### 2. Запуск координатора на локальном ПК

Запустите координатор:
```bash
./target/release/unicred-miner coord
```
Координатор начнет слушать входящие подключения на `127.0.0.1:9333`, опрашивать блокчейн Unichain каждую секунду и отслеживать смену раундов.

---

### 3. Автоматическое подключение десятков GPU-серверов

Создайте файл `servers.txt` со списком ваших арендованных серверов (Vast.ai, RunPod и др.):

```text
# servers.txt
root@194.87.12.34:22 -i ~/.ssh/vast_id_rsa
root@109.205.45.67:12345 -i ~/.ssh/runpod_key
user@gpu-box-3.cloud:22 -i ~/.ssh/id_rsa
```

Запустите супервизор:
```bash
python3 scripts/cluster_ssh.py start
```

Скрипт автоматически:
1. Подключится к каждому серверу по SSH.
2. Пробросит reverse-туннель: `порт 9333 удаленного сервера -> порт 9333 координатора на вашем ПК`.
3. Скопирует исходники CUDA-майнера `unicred_gpu.cu` на сервер.
4. Скомпилирует майнер под архитектуру GPU сервера (`nvcc -O3 --use_fast_math`).
5. Запустит фоновые воркеры на всех видеокартах сервера.
6. Вы увидите подключение всех серверов и суммарный хешрейт в окне координатора!

Чтобы остановить все удаленные воркеры и закрыть туннели:
```bash
python3 scripts/cluster_ssh.py stop
```

---

### 4. Ручной запуск на отдельном сервере (без python-супервизора)

Если вы хотите запустить воркер на конкретном сервере вручную:

1. Подключитесь к серверу по SSH с пробросом порта координатора:
   ```bash
   ssh -R 9333:127.0.0.1:9333 root@remote-ip -p 22 -i your_key.pem
   ```
2. Скопируйте папку `shaders/` и скрипт `scripts/deploy_box.sh` на сервер:
   ```bash
   scp -P 22 -i your_key.pem -r shaders scripts root@remote-ip:~/
   ```
3. На удаленном сервере запустите:
   ```bash
   COORD="127.0.0.1:9333" NAME="box-1" bash scripts/deploy_box.sh
   ```

---

## Архитектура видеокарт и компиляция CUDA

Файл `shaders/unicred_gpu.cu` является полностью автономным бинарником. Для его сборки на сервере нужен только установленный CUDA Toolkit (`nvcc`).

Сборка под конкретные архитектуры:
- **RTX 4080 / 4090 (Ada Lovelace)**:
  ```bash
  nvcc -O3 -std=c++17 -arch=sm_89 --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu
  ```
- **RTX 5080 / 5090 (Blackwell)**:
  ```bash
  nvcc -O3 -std=c++17 -arch=sm_120 --use_fast_math shaders/unicred_gpu.cu -o unicred-gpu
  ```
- **Fatbin (все архитектуры sm_86, sm_89, sm_90, sm_120)**:
  ```bash
  make gpu
  ```

Самопроверка GPU (self-test):
```bash
./unicred-gpu --self-test
```
Сверяет вывод вычислений видеокарты с CPU-реализацией для 1,000,000 хешей и выводит чистый хешрейт.

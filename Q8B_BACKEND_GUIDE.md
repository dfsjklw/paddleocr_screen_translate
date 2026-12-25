# Q8B 后端服务使用说明

更新时间：2026-12-19

## 1. 服务总览

| 节点 | 服务名 | 监听地址 | 模型 / 引擎 | 用途 |
| :--- | :--- | :--- | :--- | :--- |
| **Q8B** (`192.168.31.144`) | `nllb-mt.service` | `http://192.168.31.144:8080` | `NLLB-200-distilled-600M` (CTranslate2 INT8 + 24,989 英中 `vmap`) | 英译中（`eng_Latn → zho_Hans`）标准 OpenAI 兼容服务 |
| **A5E** (`192.168.31.203`) | `sensevoice-cpu.service` | `http://192.168.31.203:8080` | `SenseVoice-Small` INT8 (`sherpa-onnx`, 8× Cortex-A55) | 语音转文字（供 `Whispering` 使用） |

- 两个服务均已配置为 **systemd 开机自启**。
- Q8B 当前部署目录：`/home/radxa/mt-ct2-nllb/`，Python 虚拟环境：`/home/radxa/mt-npu-venv/`。

---

## 2. Q8B 翻译后端接口说明

### 2.1 健康检查
```http
GET http://192.168.31.144:8080/health
```
返回示例：
```json
{"status":"ok","model":"nllb-600m-en-zh","max_batch":16,"batch_wait_ms":12}
```

### 2.2 模型列表（OpenAI 兼容）
```http
GET http://192.168.31.144:8080/v1/models
```

### 2.3 对话补全 / 翻译（OpenAI 兼容，推荐）
```http
POST http://192.168.31.144:8080/v1/chat/completions
Content-Type: application/json
```
请求示例：
```bash
curl -X POST http://192.168.31.144:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{
    "model": "nllb-600m-en-zh",
    "messages": [
      {"role": "user", "content": "Hello world, this is a real-time translation test."}
    ],
    "max_tokens": 128
  }'
```
返回示例：
```json
{
  "id": "chatcmpl-xxxxxxxxxxxx",
  "object": "chat.completion",
  "created": 1797676939,
  "model": "nllb-600m-en-zh",
  "choices": [
    {
      "index": 0,
      "message": {"role": "assistant", "content": "你好世界啊这是实时翻译测试"},
      "finish_reason": "stop"
    }
  ],
  "usage": {"prompt_tokens": 8, "completion_tokens": 11, "total_tokens": 19}
}
```
> 后端会自动忽略 `system` 消息，并自动剥离常见指令前缀（如 `Translate to Chinese:`、`请将以下英文翻译为中文：`），前端无需修改 Prompt。

### 2.4 自定义直译接口（单句 / 批量）
```http
POST http://192.168.31.144:8080/translate
Content-Type: application/json
```
```json
// 单句
{"text": "Hello world", "max_length": 128}
// 批量
{"text": ["Sentence 1", "Sentence 2"], "max_length": 128}
```

---

## 3. 前端项目接入配置

### 3.1 `paddleocr_screen_translate`
编辑 `config.yaml` 的 `translator.llama` 段：
```yaml
translator:
  backend: "llama"
  llama:
    url: "http://192.168.31.144:8080"
    timeout: 30
    max_retries: 2
    parallel_requests: 16
```

### 3.2 `TranslatorX`
打开软件 → 点击标题栏 **「设置」** → 翻译引擎选择 **`OpenAI 兼容接口`（`openai`）**：
- **Base URL**：`http://192.168.31.144:8080/v1`
- **Model**：`nllb-600m-en-zh`
- **API Key**：`sk-local`（本地服务不校验密钥，任意非空字符均可）

### 3.3 `Whispering`（语音转文字，连接 A5E）
在 `C:\Software\Whispering\whispering.exe` → **Settings → Transcription**：
- **Transcription Service**：`Speaches`
- **Base URL**：`http://192.168.31.203:8080`
- **Model ID**：`sensevoice-small`（任意非空字符串均可）

---

## 4. 动态微批处理参数与实测性能

当前服务文件 `/etc/systemd/system/nllb-mt.service` 已启用 **Dynamic Micro-Batching**：
- `PORT=8080`
- `MAX_BATCH=16`
- `BATCH_WAIT_MS=12`
- 推理线程：`inter_threads=2, intra_threads=2`（`compute_type="int8"`, `use_vmap=True`）

实测 HTTP `/v1/chat/completions` 并发吞吐：

| 并发请求数（`conc`） | 总耗时 | 端到端总吞吐（tok/s） |
| :---: | :---: | :---: |
| `conc = 1` | `706.9 ms` | `25.5 tok/s` |
| `conc = 8` | `1,342.6 ms` | `129.6 tok/s` |
| `conc = 16` | `1,967.4 ms` | **`176.9 tok/s`** |
| `conc = 32` | `3,280.5 ms` | **`212.2 tok/s`** |
| `conc = 64` | `6,321.4 ms` | **`220.2 tok/s`** |

---

## 5. 常用运维命令（SSH 登录 `radxa@192.168.31.144`）

```bash
# 查看服务状态
systemctl status nllb-mt.service

# 重启服务
sudo systemctl restart nllb-mt.service

# 查看实时日志
journalctl -u nllb-mt.service -f

# 停止 / 启动服务
sudo systemctl stop nllb-mt.service
sudo systemctl start nllb-mt.service
```

若需调整批大小或等待窗口，编辑 `/etc/systemd/system/nllb-mt.service` 中的 `MAX_BATCH` / `BATCH_WAIT_MS` 后执行：
```bash
sudo systemctl daemon-reload && sudo systemctl restart nllb-mt.service
```

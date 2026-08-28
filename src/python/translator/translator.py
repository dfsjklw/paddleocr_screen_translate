"""
translator/translator.py — 翻译模块

通过 llama.cpp HTTP API 进行翻译，支持并行请求。
TranslatorBackend 抽象基类支持未来添加其他翻译服务。
"""
import requests
import time
from abc import ABC, abstractmethod
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass, field
from requests.adapters import HTTPAdapter
from typing import Optional

from ..config.settings import TranslatorConfig, AppConfig

# 翻译提示词现在由 config.yaml + GUI 动态配置


@dataclass
class TranslationResult:
    text: str
    original: str
    status: str = "ok"     # ok | error | timeout
    elapsed_ms: float = 0.0
    error_msg: str = ""


class TranslatorBackend(ABC):
    """翻译后端抽象基类"""

    @abstractmethod
    def translate_one(self, text: str) -> TranslationResult:
        ...

    def translate_batch(
        self, texts: list[str], parallel: int = 4
    ) -> list[TranslationResult]:
        """并行翻译多条文本"""
        results: list[TranslationResult] = [None] * len(texts)
        # 复用常驻线程池，避免每次批量翻译都重建线程
        executor = self._get_executor(parallel)
        future_to_idx = {
            executor.submit(self.translate_one, t): i
            for i, t in enumerate(texts)
        }
        for future in as_completed(future_to_idx):
            idx = future_to_idx[future]
            try:
                results[idx] = future.result()
            except Exception as e:
                results[idx] = TranslationResult(
                    text=texts[idx], original=texts[idx],
                    status="error", error_msg=str(e),
                )
        return results

    def _get_executor(self, parallel: int) -> ThreadPoolExecutor:
        """获取常驻翻译线程池；并发数变化时重建"""
        parallel = max(1, int(parallel))
        if self._executor is None or self._executor_workers != parallel:
            if self._executor is not None:
                self._executor.shutdown(wait=False)
            self._executor = ThreadPoolExecutor(max_workers=parallel)
            self._executor_workers = parallel
        return self._executor

    def close(self):
        """释放资源（可选，默认空实现）"""
        if self._executor is not None:
            self._executor.shutdown(wait=False)
            self._executor = None

    # 常驻线程池（translate_batch 首次调用时懒初始化）
    _executor: Optional[ThreadPoolExecutor] = None
    _executor_workers: int = 0


class LlamaCppTranslator(TranslatorBackend):
    """
    llama.cpp HTTP API 翻译后端
    使用 OpenAI 兼容的 /v1/chat/completions 接口
    """

    def __init__(self, config: TranslatorConfig, app_config: AppConfig):
        self._url = config.llama.url.rstrip("/") + "/v1/chat/completions"
        self._timeout = config.llama.timeout
        self._max_retries = config.llama.max_retries
        self._params = config.llama.inference_params
        self._translate_prompt = config.llama.translate_prompt
        # 复用 HTTP 连接（keep-alive），避免每条翻译请求重复 TCP 握手
        self._session = requests.Session()
        adapter = HTTPAdapter(pool_connections=8, pool_maxsize=8)
        self._session.mount("http://", adapter)
        self._session.mount("https://", adapter)

    def _build_prompt(self, text: str) -> str:
        return self._translate_prompt.format(text=text)

    def translate_one(self, text: str) -> TranslationResult:
        if not text.strip():
            return TranslationResult(text="", original=text, status="ok")

        prompt = self._build_prompt(text)
        payload = {
            "messages": [
                {"role": "system", "content": ""},
                #{"role": "system", "content": "You are a professional translator. Output only the translation."},
                {"role": "user", "content": prompt},
            ],
            "temperature": self._params.get("temperature", 0.7),
            "top_k": self._params.get("top_k", 20),
            "top_p": self._params.get("top_p", 0.6),
            "repeat_penalty": self._params.get("repeat_penalty", 1.05),
            "n_predict": self._params.get("n_predict", 512),
            "stream": False,
        }

        t0 = time.perf_counter()
        last_err = ""

        for attempt in range(self._max_retries + 1):
            try:
                resp = self._session.post(
                    self._url, json=payload,
                    timeout=(5, self._timeout),  # (connect, read)
                )
                resp.raise_for_status()
                data = resp.json()

                # 解析 OpenAI 兼容格式
                content = data["choices"][0]["message"]["content"].strip()
                elapsed = (time.perf_counter() - t0) * 1000
                return TranslationResult(
                    text=content, original=text,
                    status="ok", elapsed_ms=elapsed,
                )

            except requests.exceptions.Timeout:
                last_err = "timeout"
            except requests.exceptions.ConnectionError:
                last_err = "connection_error"
            except Exception as e:
                last_err = str(e)

            # 指数退避重试
            if attempt < self._max_retries:
                time.sleep(2 ** attempt)  # 1s, 2s

        elapsed = (time.perf_counter() - t0) * 1000
        return TranslationResult(
            text=text, original=text,
            status="error", elapsed_ms=elapsed,
            error_msg=last_err,
        )

    def close(self):
        """关闭常驻线程池与 HTTP 会话"""
        super().close()
        try:
            self._session.close()
        except Exception:
            pass


def create_translator(config: AppConfig) -> TranslatorBackend:
    """工厂函数：根据配置创建翻译后端"""
    backend = config.translator.backend
    if backend == "llama":
        return LlamaCppTranslator(config.translator, config)
    raise ValueError(f"Unknown translator backend: {backend}")

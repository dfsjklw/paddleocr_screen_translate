"""
logger/__init__.py — 日志包

提供所有日志模块共享的大小轮转工具，防止日志文件无限增长。
"""
import os

# 单个日志文件大小上限（字节），超过后轮转
MAX_LOG_SIZE = 5 * 1024 * 1024
# 保留的历史备份数量（path.1 ~ path.N，最旧的被删除）
MAX_BACKUP_COUNT = 3


def rotate_log_if_needed(path: str) -> None:
    """日志文件超过大小上限时轮转：path → path.1 → path.2 ...

    失败时静默忽略（轮转不应影响正常日志写入）。
    """
    try:
        if not os.path.exists(path) or os.path.getsize(path) <= MAX_LOG_SIZE:
            return
        oldest = f"{path}.{MAX_BACKUP_COUNT}"
        if os.path.exists(oldest):
            os.remove(oldest)
        for i in range(MAX_BACKUP_COUNT - 1, 0, -1):
            src = f"{path}.{i}"
            if os.path.exists(src):
                os.replace(src, f"{path}.{i + 1}")
        os.replace(path, f"{path}.1")
    except OSError:
        pass

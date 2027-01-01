"""Sentence embeddings: all-MiniLM-L6-v2 through ONNX, so PyTorch is not needed."""

import logging
from functools import lru_cache

import numpy as np

log = logging.getLogger(__name__)
MODEL = "sentence-transformers/all-MiniLM-L6-v2"


@lru_cache(maxsize=1)
def _model():
    from fastembed import TextEmbedding

    return TextEmbedding(MODEL)


def embed(texts: list[str]) -> np.ndarray:
    """Unit-length vectors, one row per text."""
    if not texts:
        return np.zeros((0, 384), dtype=np.float32)
    vectors = np.asarray(list(_model().embed(texts)), dtype=np.float32)
    return vectors / np.maximum(np.linalg.norm(vectors, axis=1, keepdims=True), 1e-9)

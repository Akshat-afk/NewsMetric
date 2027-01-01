"""A version of the ranking: its weights, and what it has learned about which stories newsrooms pick up."""

import time
from dataclasses import asdict, dataclass, field

import numpy as np

from .fields import FIELD_TOPICS, FIELD_WEIGHTS
from .scoring import WEIGHTS


def starting_weights() -> dict:
    return {"world": dict(WEIGHTS), **{topic: dict(FIELD_WEIGHTS) for topic in FIELD_TOPICS}}


@dataclass
class Model:
    version: int = 1
    created_at: float = field(default_factory=time.time)
    weights: dict = field(default_factory=starting_weights)
    instinct: list | None = None  # one number per embedding dimension
    scale: list | None = None     # instinct values at the 0th, 1st ... 100th percentile of events

    def pickup(self, vector: np.ndarray) -> float | None:
        """0 to 3: where this event falls among all events for newsroom interest. None before anything was learned."""
        if self.instinct is None:
            return None
        vector = vector / max(float(np.linalg.norm(vector)), 1e-9)
        value = float(vector @ np.asarray(self.instinct))
        return round(3 * float(np.interp(value, self.scale, np.linspace(0, 1, len(self.scale)))), 3)

    def to_dict(self) -> dict:
        return asdict(self)

    @classmethod
    def from_dict(cls, data: dict) -> "Model":
        return cls(**data)

"""NewsMetric: ranks the day's news events by how much they matter."""

__version__ = "1.1.0"

import warnings

# numpy on macOS reports matrix products with finite, correct results as overflows (Apple's Accelerate library).
warnings.filterwarnings("ignore", message=".* encountered in matmul", category=RuntimeWarning)

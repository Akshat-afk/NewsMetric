"""Shrink the language model from 90 to 23 MB for the phone apps: python engine/shrink_model.py FOLDER_OF_MODEL engine/phone

Whole numbers of 8 bits instead of fractions of 32. On a day of 2,936 articles the top 20 stories stayed the same, and 78 of the top 80.
Needs: pip install onnx onnxruntime
"""

import shutil
import sys
from pathlib import Path

from onnxruntime.quantization import QuantType, quantize_dynamic

source, out = map(Path, sys.argv[1:3])
out.mkdir(parents=True, exist_ok=True)
quantize_dynamic(source / "model.onnx", out / "model.onnx", weight_type=QuantType.QInt8, per_channel=True)
shutil.copyfile(source / "tokenizer.json", out / "tokenizer.json")

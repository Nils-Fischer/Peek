# /// script
# dependencies = ["nbformat", "nbclient", "ipykernel", "matplotlib", "pandas"]
# ///
"""Build and execute the sample notebook used by the renderer tests.

    uv run scripts/make_sample.py
"""

from pathlib import Path

import nbformat
from nbclient import NotebookClient
from nbformat.v4 import new_code_cell, new_markdown_cell, new_notebook, new_raw_cell

OUT = Path(__file__).resolve().parent.parent / "core/nbhtml/tests/fixtures/sample.ipynb"

cells = [
    new_markdown_cell(
        "# Peek sample notebook\n\n"
        "Inline math $e^{i\\pi} + 1 = 0$, and display math:\n\n"
        "$$\\int_0^1 x^2\\,dx = \\tfrac{1}{3}$$\n\n"
        "| a | b |\n|---|---|\n| 1 | 2 |\n\n"
        "- [x] task list\n- ~~strike~~ and `inline code`\n\n"
        "```python\nprint('fenced code')\n```"
    ),
    new_code_cell('import sys\nprint("hello stdout")\nprint("a warning", file=sys.stderr)'),
    new_code_cell(
        "import pandas as pd\n"
        'pd.DataFrame({"x": [1, 2, 3], "y": [1.5, 2.5, 3.5]})'
    ),
    new_code_cell(
        "%matplotlib inline\n"
        "import matplotlib.pyplot as plt\n"
        "plt.plot([0, 1, 2, 3], [0, 1, 4, 9])\n"
        "plt.title('squares')\n"
        "plt.show()"
    ),
    new_code_cell(
        "from IPython.display import HTML, SVG, Math, display\n"
        "display(Math(r'\\sum_{n=1}^\\infty \\frac{1}{n^2} = \\frac{\\pi^2}{6}'))\n"
        "display(SVG('<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"80\" height=\"40\">"
        "<rect width=\"80\" height=\"40\" rx=\"8\" fill=\"#3b5bdb\"/></svg>'))\n"
        "display(HTML('<b>bold html</b><script>document.body.dataset.pwned = 1</script>'))"
    ),
    new_code_cell(
        "import time\n"
        "for i in range(1, 6):\n"
        "    print(f'\\rprogress {i}/5', end='', flush=True)\n"
        "print()"
    ),
    new_code_cell("def f(x):\n    return 1 / x\n\nf(0)"),
    new_raw_cell("raw cell: <not html>"),
]

nb = new_notebook(cells=cells)
nb.metadata["kernelspec"] = {"name": "python3", "display_name": "Python 3", "language": "python"}
NotebookClient(nb, kernel_name="python3", allow_errors=True, timeout=120).execute()
OUT.parent.mkdir(parents=True, exist_ok=True)
nbformat.write(nb, OUT)
print(f"wrote {OUT}")

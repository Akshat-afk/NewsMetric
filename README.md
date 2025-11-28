## 📄 README: NewsMetric - Data-Driven Assessment of News Importance

**NewsMetric** is a hybrid news ranking pipeline designed to overcome information overload by systematically assessing the global importance of news articles. It integrates explicit linguistic feature engineering with implicit semantic clustering to yield a robust, interpretable $\texttt{FinalScore}$ for prioritization.

-----

## 🚀 Core Functionality

The $\texttt{hybrid\_rerank.py}$ script implements a multi-stage importance assessment, functioning in both **Unsupervised** and **Supervised** modes.

1.  **Feature Engineering:** Extracts explicit structural and linguistic cues (entity counts, crisis keywords, numeric magnitude).
2.  **Semantic Clustering:** Groups semantically related articles into "events" to measure collective media attention ($\texttt{cluster\_size}$) and counter redundant reporting.
3.  **Hybrid Scoring:** Combines these feature groups using weighted aggregation (Unsupervised) or a supervised meta-model (LightGBM/Ridge Regression) to produce a $\texttt{FinalScore} \in [0, 1]$.

-----

## 🛠️ Requirements and Setup

To run $\texttt{hybrid\_rerank.py}$, you will need the following Python packages and data:

### Prerequisites

  * Python 3.8+
  * $\texttt{git}$ (optional, for cloning)

### Installation

1.  **Clone the Repository (Optional):**
    ```bash
    git clone [your-repo-link]
    cd NewsMetric
    ```
2.  **Install Python Dependencies:**
    ```bash
    pip install pandas numpy scikit-learn sentence-transformers spacy lightgbm
    ```
3.  **Download the spaCy Language Model:**
    ```bash
    python -m spacy download en_core_web_sm
    ```

-----

## 📂 Input Data Format

The pipeline requires an input CSV file containing raw news data. The file must include the following column headers:

| Header | Description | Example |
| :--- | :--- | :--- |
| $\texttt{Heading}$ | The title of the article. | "Major Policy Shift Announced" |
| $\texttt{Article}$ | The full body text of the article. | "The government today unveiled..." |
| $\texttt{NewsType}$ | The general category of the news. | "Politics" or "Economy" |
| $\texttt{Date}$ | Publication date. | "2023-10-26" |
| $\texttt{Label}$ | **(Optional)** A numerical importance score for supervised training. | $\texttt{0.0}$ (low) to $\texttt{1.0}$ (high) |

-----

## ⚙️ Running the Pipeline

The main execution is handled by the $\texttt{rerank\_pipeline}$ function within the script.

### Command Line Execution

If you wish to run the script directly from the command line (assuming you have a file named $\texttt{Articles.csv}$ in the root directory):

```bash
python hybrid_rerank.py
```

*(Note: The $\texttt{if \_\_name\_\_ == "\_\_main\_\_"}$ block currently uses an absolute path: $\texttt{"/Users/akki/Desktop/AKKI/college/NewsMetric/Articles.csv"}$. **Replace this path** with the relative path to your input file, e.g., $\texttt{"articles.csv"}$, for standard operation.)*

### Output Files

The script generates three output files:

1.  **$\texttt{ranked\_articles\_hybrid.csv}$:** The full dataset sorted by the final $\texttt{FinalScore}$ (descending), including all calculated features (e.g., $\texttt{gpe\_count}$, $\texttt{cluster\_size}$, $\texttt{proto\_sim}$).
2.  **$\texttt{top10.csv}$:** A summary of the 10 highest-ranked articles.
3.  **$\texttt{bottom10.csv}$:** A summary of the 10 lowest-ranked articles.

-----

## 🔧 Customization and Configuration

The following parameters can be adjusted within the $\texttt{hybrid\_rerank.py}$ file:

| Parameter | Default Value | Description |
| :--- | :--- | :--- |
| $\texttt{EMBED\_MODEL}$ | $\texttt{"all-MiniLM-L6-v2"}$ | Transformer model used for embeddings. Can be changed to other $\texttt{sentence\_transformers}$ models. |
| $\texttt{CLUSTER\_DISTANCE\_THRESHOLD}$ | $\texttt{0.55}$ | Controls the tightness of semantic clusters. **Lower values = more, smaller clusters** (fewer articles per event). |
| $\texttt{UNSUPERVISED\_WEIGHTS}$ | $\texttt{\{... : 0.45, 0.35, 0.20\}}$ | Adjust these weights to change the balance between Rule, Cluster, and Prototype contributions in the unsupervised mode. |
| $\texttt{KEYHEADWORDS}$ | $\texttt{[\text{list of 14 words}]}$ | Edit this list to tune the linguistic feature extraction to specific domains (e.g., finance, technology). |

-----

## 🤝 Contribution and Contact

For questions, issues, or potential extensions (e.g., implementing the Contextual Relevance Layer), please contact the authors:

  * Akshat Bhadani: $\texttt{e22cseu1417@bennett.edu.in}$
  * Satvik Karan: $\texttt{e22cseu1332@bennett.edu.in}$
  * Sargam Tyagi: $\texttt{e22cseu1583@bennett.edu.in}$
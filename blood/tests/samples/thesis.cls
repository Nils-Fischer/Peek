% thesis.cls: a minimal thesis class based on report.
\NeedsTeXFormat{LaTeX2e}
\ProvidesClass{thesis}[2026/10/12 v0.3 Thesis class]

\DeclareOption{draft}{\PassOptionsToClass{draft}{report}}
\DeclareOption*{\PassOptionsToClass{\CurrentOption}{report}}
\ProcessOptions\relax
\LoadClass[a4paper,11pt,twoside]{report}

\RequirePackage[margin=2.5cm,bindingoffset=1cm]{geometry}
\RequirePackage{fancyhdr}

\newcommand*{\supervisor}[1]{\gdef\@supervisor{#1}}
\supervisor{}

\renewcommand{\maketitle}{%
  \begin{titlepage}
    \centering
    {\LARGE\bfseries \@title \par}
    \vspace{2cm}
    {\large \@author \par}
    \vfill
    Supervisor: \@supervisor \par
    \@date
  \end{titlepage}}

\pagestyle{fancy}
\fancyhead[LE,RO]{\thepage}
\fancyhead[RE]{\leftmark}

\if@twoside
  \fancyhead[LE,RO]{\thepage}
\else
  \fancyhead[R]{\thepage}
\fi

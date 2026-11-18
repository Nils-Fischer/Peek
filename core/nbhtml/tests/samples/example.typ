#set page(paper: "a4", margin: 2cm)
#set text(font: "New Computer Modern", size: 11pt)

= Introduction
This is *bold*, _emphasis_ and `raw` text, with a #link("https://typst.app")[link].

== Math
The area of a circle is $A = pi r^2$, and
$ sum_(k=1)^n k = (n(n+1)) / 2 $

#let total(items) = items.fold(0, (sum, x) => sum + x)
#let prices = (3, 5, 8)
The total is #total(prices).

#for (i, price) in prices.enumerate() [
  - Item #(i + 1): #price EUR
]

#if total(prices) > 10 { [Expensive.] } else { [Cheap.] }

// A line comment
/* A block comment */
#figure(table(columns: 2, [Name], [Size], [A], [1]), caption: [A table])

; Typst highlighting using Zed capture names.

(line_comment) @comment
(block_comment) @comment
(shebang) @preproc

(identifier) @variable
(string) @string
(int) @number
(float) @number
(numeric) @number
(bool) @boolean
(none) @constant
(auto) @constant

[
  "let" "set" "show" "context" "if" "else" "for" "while"
  "return" "import" "include" "as" "and" "or" "not" "in"
] @keyword

(call function: (identifier) @function)
(call function: (field_access field: (identifier) @function.method))
(let_binding name: (identifier) @function.definition)

(heading) @title
(heading_marker) @title
(strong) @emphasis.strong
(emph) @emphasis
(raw_span) @text.literal
(raw_block) @text.literal
(url) @link_uri
(reference) @link_text
(label) @label
(list_marker) @punctuation.list_marker
(enum_marker) @punctuation.list_marker
(escape) @string.escape

["(" ")" "[" "]" "{" "}"] @punctuation.bracket
["," ";" "." ":"] @punctuation.delimiter
["#" "$"] @punctuation.special

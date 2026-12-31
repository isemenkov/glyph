; What a rendered view draws otherwise than as written. `conceal.rs` reads
; the bytes of each capture; anything not captured shows.

(atx_heading) @heading

[
  (setext_h1_underline)
  (setext_h2_underline)
] @underline

[
  (list_marker_minus)
  (list_marker_plus)
  (list_marker_star)
] @bullet

(task_list_marker_unchecked) @unchecked
(task_list_marker_checked) @checked

[
  (block_quote_marker)
  (block_continuation)
] @quote

(thematic_break) @rule

(fenced_code_block_delimiter) @fence

(pipe_table) @table

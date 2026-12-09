# Databases

Database features moved out of Glyph in change
[236](../plans/changes/236-databases-to-querion.md) to Querion, a
separate graphical database client that started as a copy of Glyph's
crates with their history: <https://github.com/isemenkov/querion>.

Glyph 0.12.30 is the last version with them: the helper `glyph-db`, its
protocol `glyph-db-protocol`, the SQL lexer `glyph-sql`, connections in
`databases.toml`, credentials and the keyring, SQL consoles, result
grids, the schema tree, completion from a schema, export, ssh tunnels
and Docker containers (phase 6, change
[078](../plans/changes/078-phase-6-databases.md), and the changes it
lists). This page held their design up to then; it is in Glyph's
history at that version and in Querion.

Glyph keeps SQL as a language: the `sql` grammar, highlighting,
indentation, folding and `.sql` files (change
[185](../plans/changes/185-sql-language.md),
[syntax.md](syntax.md)).

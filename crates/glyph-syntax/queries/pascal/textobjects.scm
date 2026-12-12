(defProc
  body: (block (kBegin) . [(_) ";"]+ @function.inside . (kEnd))) @function.around
(defProc) @function.around
(declProc) @function.around
(lambda
  body: (block (kBegin) . [(_) ";"]+ @function.inside . (kEnd))) @function.around
(lambda) @function.around

(declType
  type: (declClass
    [(declSection) (declField) (declProc) (declProp) (declTypes) (declVars) (declConsts) (declVariant) (comment) (pp)]+ @type.inside
    .
    (kEnd))) @type.around
(declType
  type: (declIntf
    [(declSection) (declProc) (declProp) (comment) (pp)]+ @type.inside
    .
    (kEnd))) @type.around
(declType
  type: (declHelper
    [(declSection) (declField) (declProc) (declProp) (declVars) (declConsts) (comment) (pp)]+ @type.inside
    .
    (kEnd))) @type.around
(declType type: [(declClass) (declIntf) (declHelper)]) @type.around
(declType type: (type (declEnum) @type.inside)) @type.around

(declArgs (declArg) @parameter.inside)
(declPropArgs (declArg) @parameter.inside)
(exprArgs (_) @parameter.inside)
(exprBrackets (_) @parameter.inside)
(exprTpl args: (_) @parameter.inside)
(typerefArgs (_) @parameter.inside)
(genericArgs (genericArg) @parameter.inside)
(declEnum (declEnumValue) @parameter.inside)
(recInitializer (recInitializerField) @parameter.inside)
(arrInitializer (_) @parameter.inside)
(declClass parent: (typeref) @parameter.inside)
(declIntf parent: (typeref) @parameter.inside)

(comment) @comment.inside @comment.around

(assignment lhs: (_) @key.inside rhs: (_) @value.inside) @key.around @value.around
(declConst
  name: (_) @key.inside
  defaultValue: (defaultValue (kEq) . (_) @value.inside)) @key.around @value.around
(declVar name: (identifier) @key.inside type: (_) @value.inside) @key.around @value.around
(declField name: (identifier) @key.inside type: (_) @value.inside) @key.around @value.around
(declArg name: (identifier) @key.inside type: (_) @value.inside) @key.around @value.around
(recInitializerField name: (_) @key.inside value: (_) @value.inside) @key.around @value.around

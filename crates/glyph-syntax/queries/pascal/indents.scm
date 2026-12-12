[
  (declArgs)
  (declPropArgs)
  (declEnum)
  (exprParens)
  (exprBrackets)
  (recInitializer)
  (arrInitializer)
] @indent

(block (kEnd) @indent.close) @indent.tag
(asm (kEnd) @indent.close) @indent.tag
(try [(kExcept) (kFinally) (kEnd)] @indent.close) @indent.tag
(case [(kElse) (kEnd)] @indent.close) @indent.tag
(repeat (kUntil) @indent.close) @indent.tag
(declClass (kEnd) @indent.close) @indent.tag
(declIntf (kEnd) @indent.close) @indent.tag
(declHelper (kEnd) @indent.close) @indent.tag
(exprCall ")" @indent.close) @indent.tag
(exprSubscript "]" @indent.close) @indent.tag

(declClass [(kClass) (kRecord) (kObject) ")"] @indent.after)
(declIntf [(kInterface) (kDispInterface) ")" (guid)] @indent.after)
(declUses (kUses) @indent.after)
(declVars [(kVar) (kThreadvar)] @indent.after)
(declConsts [(kConst) (kResourcestring)] @indent.after)
(declTypes (kType) @indent.after)
(declLabels (kLabel) @indent.after)
(declSection [(kPublished) (kPublic) (kProtected) (kPrivate) (kRequired) (kOptional)] @indent.after)
(if (kThen) @indent.after)
(ifElse [(kThen) (kElse)] @indent.after)
(while (kDo) @indent.after)
(for (kDo) @indent.after)
(foreach (kDo) @indent.after)
(with (kDo) @indent.after)
(exceptionHandler (kDo) @indent.after)
(caseLabel ":" @indent.after)

(ERROR
  [
    (kBegin)
    (kAsm)
    (kTry)
    (kExcept)
    (kFinally)
    (kRepeat)
    (kCase)
    (kRecord)
    (kClass)
    (kThen)
    (kElse)
    (kDo)
    "("
    "["
  ] @indent.after)

[
  (literalString)
  (comment)
  (asmBody)
] @indent.ignore

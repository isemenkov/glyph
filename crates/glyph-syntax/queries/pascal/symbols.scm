(unit (moduleName) @name) @symbol.module
(program (moduleName) @name) @symbol.module
(library (moduleName) @name) @symbol.module

(declType name: [(identifier) (genericTpl entity: (identifier))] @name) @symbol.type_parameter
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (declClass [(kClass) (kObject) (kObjcclass) (kObjccategory)])) @symbol.class
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (declClass (kRecord))) @symbol.struct
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (declClass (kObjcprotocol))) @symbol.interface
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (declIntf)) @symbol.interface
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (declHelper)) @symbol.class
(declType name: [(identifier) (genericTpl entity: (identifier))] @name type: (type (declEnum))) @symbol.enum

(declEnumValue name: (identifier) @name) @symbol.enum_member
(declField name: (identifier) @name) @symbol.field
(declProp name: (identifier) @name) @symbol.property

(interface (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.function)
(implementation (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.function)
(program (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.function)
(library (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.function)
(root (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.function)

(declClass (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.method)
(declSection (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.method)
(declIntf (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.method)
(declHelper (declProc [(kProcedure) (kFunction)] name: (_) @name) @symbol.method)

(interface (declProc (kOperator) name: (_) @name) @symbol.operator)
(implementation (declProc (kOperator) name: (_) @name) @symbol.operator)
(program (declProc (kOperator) name: (_) @name) @symbol.operator)
(library (declProc (kOperator) name: (_) @name) @symbol.operator)
(root (declProc (kOperator) name: (_) @name) @symbol.operator)
(declClass (declProc (kOperator) name: (_) @name) @symbol.operator)
(declSection (declProc (kOperator) name: (_) @name) @symbol.operator)
(declIntf (declProc (kOperator) name: (_) @name) @symbol.operator)
(declHelper (declProc (kOperator) name: (_) @name) @symbol.operator)

(declClass (declProc [(kConstructor) (kDestructor)] name: (_) @name) @symbol.constructor)
(declSection (declProc [(kConstructor) (kDestructor)] name: (_) @name) @symbol.constructor)
(declHelper (declProc [(kConstructor) (kDestructor)] name: (_) @name) @symbol.constructor)

(defProc header: (declProc [(kProcedure) (kFunction)] name: (_) @name)) @symbol.function
(defProc header: (declProc [(kProcedure) (kFunction)] name: (genericDot) @name)) @symbol.method
(defProc header: (declProc (kOperator) name: (_) @name)) @symbol.operator
(defProc header: (declProc [(kConstructor) (kDestructor)] name: (_) @name)) @symbol.constructor

(interface (declConsts (declConst name: (identifier) @name) @symbol.constant))
(implementation (declConsts (declConst name: (identifier) @name) @symbol.constant))
(program (declConsts (declConst name: (identifier) @name) @symbol.constant))
(library (declConsts (declConst name: (identifier) @name) @symbol.constant))
(root (declConsts (declConst name: (identifier) @name) @symbol.constant))
(declClass (declConsts (declConst name: (identifier) @name) @symbol.constant))
(declSection (declConsts (declConst name: (identifier) @name) @symbol.constant))
(declHelper (declConsts (declConst name: (identifier) @name) @symbol.constant))

(interface (declVars (declVar name: (identifier) @name) @symbol.variable))
(implementation (declVars (declVar name: (identifier) @name) @symbol.variable))
(program (declVars (declVar name: (identifier) @name) @symbol.variable))
(library (declVars (declVar name: (identifier) @name) @symbol.variable))
(root (declVars (declVar name: (identifier) @name) @symbol.variable))

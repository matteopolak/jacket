// Generated from the clang-c headers of the LLVM SDK by tools/developer_checks/generate_developer_binding_model.py.

clang_getCString :: (string_: CXString) -> *u8 #foreign libclang;
clang_disposeString :: (string_: CXString) -> void #foreign libclang;
clang_getFileName :: (SFile: CXFile) -> CXString #foreign libclang;

#scope_module

CINDEX_VERSION_MAJOR :: 0;
CINDEX_VERSION_MINOR :: 64;

clang_VirtualFileOverlay_create :: (options: u32) -> CXVirtualFileOverlay #foreign libclang;
clang_VirtualFileOverlay_addFileMapping :: (arg0: CXVirtualFileOverlay, virtualPath: *u8, realPath: *u8) -> CXErrorCode #foreign libclang;
clang_VirtualFileOverlay_setCaseSensitivity :: (arg0: CXVirtualFileOverlay, caseSensitive: s32) -> CXErrorCode #foreign libclang;
clang_VirtualFileOverlay_writeToBuffer :: (arg0: CXVirtualFileOverlay, options: u32, out_buffer_ptr: **u8, out_buffer_size: *u32) -> CXErrorCode #foreign libclang;
clang_free :: (buffer: *void) -> void #foreign libclang;
clang_VirtualFileOverlay_dispose :: (arg0: CXVirtualFileOverlay) -> void #foreign libclang;
clang_ModuleMapDescriptor_create :: (options: u32) -> CXModuleMapDescriptor #foreign libclang;
clang_ModuleMapDescriptor_setFrameworkModuleName :: (arg0: CXModuleMapDescriptor, name: *u8) -> CXErrorCode #foreign libclang;
clang_ModuleMapDescriptor_setUmbrellaHeader :: (arg0: CXModuleMapDescriptor, name: *u8) -> CXErrorCode #foreign libclang;
clang_ModuleMapDescriptor_writeToBuffer :: (arg0: CXModuleMapDescriptor, options: u32, out_buffer_ptr: **u8, out_buffer_size: *u32) -> CXErrorCode #foreign libclang;
clang_ModuleMapDescriptor_dispose :: (arg0: CXModuleMapDescriptor) -> void #foreign libclang;
clang_Location_isInSystemHeader :: (location: CXSourceLocation) -> s32 #foreign libclang;
clang_Location_isFromMainFile :: (location: CXSourceLocation) -> s32 #foreign libclang;
clang_getSpellingLocation :: (location: CXSourceLocation, file: *CXFile, line: *u32, column: *u32, offset: *u32) -> void #foreign libclang;
clang_getRangeStart :: (range: CXSourceRange) -> CXSourceLocation #foreign libclang;
clang_getRangeEnd :: (range: CXSourceRange) -> CXSourceLocation #foreign libclang;
clang_disposeDiagnostic :: (Diagnostic: CXDiagnostic) -> void #foreign libclang;
clang_formatDiagnostic :: (Diagnostic: CXDiagnostic, Options: u32) -> CXString #foreign libclang;
clang_defaultDiagnosticDisplayOptions :: () -> u32 #foreign libclang;
clang_getDiagnosticSeverity :: (arg0: CXDiagnostic) -> CXDiagnosticSeverity #foreign libclang;
clang_getDiagnosticLocation :: (arg0: CXDiagnostic) -> CXSourceLocation #foreign libclang;
clang_getDiagnosticSpelling :: (arg0: CXDiagnostic) -> CXString #foreign libclang;
clang_getDiagnosticNumRanges :: (arg0: CXDiagnostic) -> u32 #foreign libclang;
clang_getDiagnosticRange :: (Diagnostic: CXDiagnostic, Range: u32) -> CXSourceRange #foreign libclang;
clang_getDiagnosticNumFixIts :: (Diagnostic: CXDiagnostic) -> u32 #foreign libclang;
clang_getDiagnosticFixIt :: (Diagnostic: CXDiagnostic, FixIt: u32, ReplacementRange: *CXSourceRange) -> CXString #foreign libclang;
clang_createIndex :: (excludeDeclarationsFromPCH: s32, displayDiagnostics: s32) -> CXIndex #foreign libclang;
clang_disposeIndex :: (index: CXIndex) -> void #foreign libclang;
clang_createIndexWithOptions :: (options: *CXIndexOptions) -> CXIndex #foreign libclang;
clang_getFile :: (tu: CXTranslationUnit, file_name: *u8) -> CXFile #foreign libclang;
clang_getFileContents :: (tu: CXTranslationUnit, file: CXFile, size: *u64) -> *u8 #foreign libclang;
clang_getNumDiagnostics :: (Unit: CXTranslationUnit) -> u32 #foreign libclang;
clang_getDiagnostic :: (Unit: CXTranslationUnit, Index: u32) -> CXDiagnostic #foreign libclang;
clang_parseTranslationUnit2 :: (CIdx: CXIndex, source_filename: *u8, command_line_args: **u8, num_command_line_args: s32, unsaved_files: *CXUnsavedFile, num_unsaved_files: u32, options: u32, out_TU: *CXTranslationUnit) -> CXErrorCode #foreign libclang;
clang_disposeTranslationUnit :: (arg0: CXTranslationUnit) -> void #foreign libclang;
clang_getNullCursor :: () -> CXCursor #foreign libclang;
clang_getTranslationUnitCursor :: (arg0: CXTranslationUnit) -> CXCursor #foreign libclang;
clang_equalCursors :: (arg0: CXCursor, arg1: CXCursor) -> u32 #foreign libclang;
clang_Cursor_isNull :: (cursor: CXCursor) -> s32 #foreign libclang;
clang_getCursorKind :: (arg0: CXCursor) -> CXCursorKind #foreign libclang;
clang_isExpression :: (arg0: CXCursorKind) -> u32 #foreign libclang;
clang_getCursorSemanticParent :: (cursor: CXCursor) -> CXCursor #foreign libclang;
clang_getCursor :: (arg0: CXTranslationUnit, arg1: CXSourceLocation) -> CXCursor #foreign libclang;
clang_getCursorLocation :: (arg0: CXCursor) -> CXSourceLocation #foreign libclang;
clang_getCursorExtent :: (arg0: CXCursor) -> CXSourceRange #foreign libclang;
clang_getCursorType :: (C: CXCursor) -> CXType #foreign libclang;
clang_getTypeSpelling :: (CT: CXType) -> CXString #foreign libclang;
clang_getTypedefDeclUnderlyingType :: (C: CXCursor) -> CXType #foreign libclang;
clang_getEnumDeclIntegerType :: (C: CXCursor) -> CXType #foreign libclang;
clang_getEnumConstantDeclValue :: (C: CXCursor) -> s64 #foreign libclang;
clang_getEnumConstantDeclUnsignedValue :: (C: CXCursor) -> u64 #foreign libclang;
clang_Cursor_isBitField :: (C: CXCursor) -> u32 #foreign libclang;
clang_getFieldDeclBitWidth :: (C: CXCursor) -> s32 #foreign libclang;
clang_Cursor_getNumArguments :: (C: CXCursor) -> s32 #foreign libclang;
clang_Cursor_getArgument :: (C: CXCursor, i: u32) -> CXCursor #foreign libclang;
clang_getCanonicalType :: (T: CXType) -> CXType #foreign libclang;
clang_isConstQualifiedType :: (T: CXType) -> u32 #foreign libclang;
clang_isVolatileQualifiedType :: (T: CXType) -> u32 #foreign libclang;
clang_getPointeeType :: (T: CXType) -> CXType #foreign libclang;
clang_getTypeDeclaration :: (T: CXType) -> CXCursor #foreign libclang;
clang_getResultType :: (T: CXType) -> CXType #foreign libclang;
clang_getNumArgTypes :: (T: CXType) -> s32 #foreign libclang;
clang_getArgType :: (T: CXType, i: u32) -> CXType #foreign libclang;
clang_isFunctionTypeVariadic :: (T: CXType) -> u32 #foreign libclang;
clang_getArrayElementType :: (T: CXType) -> CXType #foreign libclang;
clang_getArraySize :: (T: CXType) -> s64 #foreign libclang;
clang_Type_getAlignOf :: (T: CXType) -> s64 #foreign libclang;
clang_Type_getSizeOf :: (T: CXType) -> s64 #foreign libclang;
clang_Cursor_getOffsetOfField :: (C: CXCursor) -> s64 #foreign libclang;
clang_visitChildren :: (parent: CXCursor, visitor: CXCursorVisitor, client_data: CXClientData) -> u32 #foreign libclang;
clang_getCursorSpelling :: (arg0: CXCursor) -> CXString #foreign libclang;
clang_getCursorDefinition :: (arg0: CXCursor) -> CXCursor #foreign libclang;
clang_isCursorDefinition :: (arg0: CXCursor) -> u32 #foreign libclang;
clang_Cursor_getRawCommentText :: (C: CXCursor) -> CXString #foreign libclang;
clang_getTokenKind :: (arg0: CXToken) -> CXTokenKind #foreign libclang;
clang_getTokenSpelling :: (arg0: CXTranslationUnit, arg1: CXToken) -> CXString #foreign libclang;
clang_getTokenLocation :: (arg0: CXTranslationUnit, arg1: CXToken) -> CXSourceLocation #foreign libclang;
clang_getTokenExtent :: (arg0: CXTranslationUnit, arg1: CXToken) -> CXSourceRange #foreign libclang;
clang_tokenize :: (TU: CXTranslationUnit, Range: CXSourceRange, Tokens: **CXToken, NumTokens: *u32) -> void #foreign libclang;
clang_annotateTokens :: (TU: CXTranslationUnit, Tokens: *CXToken, NumTokens: u32, Cursors: *CXCursor) -> void #foreign libclang;
clang_disposeTokens :: (TU: CXTranslationUnit, Tokens: *CXToken, NumTokens: u32) -> void #foreign libclang;
clang_Cursor_Evaluate :: (C: CXCursor) -> CXEvalResult #foreign libclang;
clang_EvalResult_getKind :: (E: CXEvalResult) -> CXEvalResultKind #foreign libclang;
clang_EvalResult_getAsInt :: (E: CXEvalResult) -> s32 #foreign libclang;
clang_EvalResult_getAsLongLong :: (E: CXEvalResult) -> s64 #foreign libclang;
clang_EvalResult_isUnsignedInt :: (E: CXEvalResult) -> u32 #foreign libclang;
clang_EvalResult_getAsUnsigned :: (E: CXEvalResult) -> u64 #foreign libclang;
clang_EvalResult_getAsDouble :: (E: CXEvalResult) -> float64 #foreign libclang;
clang_EvalResult_dispose :: (E: CXEvalResult) -> void #foreign libclang;

#scope_file

libclang :: #library "../internal/developer-tools/clang-bindings/clang"; @native(developer)

// Generated from the clang-c headers of the LLVM SDK by tools/developer_checks/generate_developer_binding_model.py.

#scope_module

CXStringSet :: struct {
    Strings: *CXString;
    Count: u32;
}

CXModuleCachePruneCallback :: #type (Path: *u8, UserData: *void) -> void #c_call;

CXFileUniqueID :: struct {
    data: [3] u64;
}

CXSourceRangeList :: struct {
    count: u32;
    ranges: *CXSourceRange;
}

CXDiagnosticSet :: *void;

CXLoadDiag_Error :: enum Native_Unsigned_Enum {
    None :: 0;
    Unknown :: 1;
    CannotLoad :: 2;
    InvalidFile :: 3;
}

CXDiagnosticDisplayOptions :: enum Native_Unsigned_Enum {
    DisplaySourceLocation :: 1;
    DisplayColumn :: 2;
    DisplaySourceRanges :: 4;
    DisplayOption :: 8;
    DisplayCategoryId :: 16;
    DisplayCategoryName :: 32;
}

CXTargetInfoImpl :: struct {}

CXTargetInfo :: *CXTargetInfoImpl;

CXAvailabilityKind :: enum Native_Unsigned_Enum {
    Available :: 0;
    Deprecated :: 1;
    NotAvailable :: 2;
    NotAccessible :: 3;
}

CXVersion :: struct {
    Major: s32;
    Minor: s32;
    Subminor: s32;
}

CXCursor_ExceptionSpecificationKind :: enum Native_Unsigned_Enum {
    None :: 0;
    DynamicNone :: 1;
    Dynamic :: 2;
    MSAny :: 3;
    BasicNoexcept :: 4;
    ComputedNoexcept :: 5;
    Unevaluated :: 6;
    Uninstantiated :: 7;
    Unparsed :: 8;
    NoThrow :: 9;
}

CXChoice :: enum Native_Unsigned_Enum {
    Default :: 0;
    Enabled :: 1;
    Disabled :: 2;
}

CXGlobalOptFlags :: enum_flags Native_Unsigned_Enum {
    None :: 0;
    ThreadBackgroundPriorityForIndexing :: 1;
    ThreadBackgroundPriorityForEditing :: 2;
    ThreadBackgroundPriorityForAll :: 3;
}

CXTranslationUnit_Flags :: enum_flags Native_Unsigned_Enum {
    None :: 0;
    DetailedPreprocessingRecord :: 1;
    Incomplete :: 2;
    PrecompiledPreamble :: 4;
    CacheCompletionResults :: 8;
    ForSerialization :: 16;
    CXXChainedPCH :: 32;
    SkipFunctionBodies :: 64;
    IncludeBriefCommentsInCodeCompletion :: 128;
    CreatePreambleOnFirstParse :: 256;
    KeepGoing :: 512;
    SingleFileParse :: 1024;
    LimitSkipFunctionBodiesToPreamble :: 2048;
    IncludeAttributedTypes :: 4096;
    VisitImplicitAttributes :: 8192;
    IgnoreNonErrorsFromIncludedFiles :: 16384;
    RetainExcludedConditionalBlocks :: 32768;
}

CXSaveTranslationUnit_Flags :: enum_flags Native_Unsigned_Enum {
    None :: 0;
}

CXSaveError :: enum Native_Unsigned_Enum {
    None :: 0;
    Unknown :: 1;
    TranslationErrors :: 2;
    InvalidTU :: 3;
}

CXReparse_Flags :: enum_flags Native_Unsigned_Enum {
    None :: 0;
}

CXTUResourceUsageKind :: enum Native_Unsigned_Enum {
    AST :: 1;
    Identifiers :: 2;
    Selectors :: 3;
    GlobalCompletionResults :: 4;
    SourceManagerContentCache :: 5;
    AST_SideTables :: 6;
    SourceManager_Membuffer_Malloc :: 7;
    SourceManager_Membuffer_MMap :: 8;
    ExternalASTSource_Membuffer_Malloc :: 9;
    ExternalASTSource_Membuffer_MMap :: 10;
    Preprocessor :: 11;
    PreprocessingRecord :: 12;
    SourceManager_DataStructures :: 13;
    Preprocessor_HeaderSearch :: 14;
    MEMORY_IN_BYTES_BEGIN :: 1;
    MEMORY_IN_BYTES_END :: 14;
    First :: 1;
    Last :: 14;
}

CXTUResourceUsageEntry :: struct {
    kind: CXTUResourceUsageKind;
    amount: Native_Unsigned_Long;
}

CXTUResourceUsage :: struct {
    data: *void;
    numEntries: u32;
    entries: *CXTUResourceUsageEntry;
}

CXLinkageKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    NoLinkage :: 1;
    Internal :: 2;
    UniqueExternal :: 3;
    External :: 4;
}

CXVisibilityKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    Hidden :: 1;
    Protected :: 2;
    Default :: 3;
}

CXPlatformAvailability :: struct {
    Platform: CXString;
    Introduced: CXVersion;
    Deprecated: CXVersion;
    Obsoleted: CXVersion;
    Unavailable: s32;
    Message: CXString;
}

CXLanguageKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    C :: 1;
    ObjC :: 2;
    CPlusPlus :: 3;
}

CXTLSKind :: enum Native_Unsigned_Enum {
    None :: 0;
    Dynamic :: 1;
    Static :: 2;
}

CXCursorSetImpl :: struct {}

CXCursorSet :: *CXCursorSetImpl;

CXCallingConv :: enum Native_Unsigned_Enum {
    Default :: 0;
    C :: 1;
    X86StdCall :: 2;
    X86FastCall :: 3;
    X86ThisCall :: 4;
    X86Pascal :: 5;
    AAPCS :: 6;
    AAPCS_VFP :: 7;
    X86RegCall :: 8;
    IntelOclBicc :: 9;
    Win64 :: 10;
    X86_64Win64 :: 10;
    X86_64SysV :: 11;
    X86VectorCall :: 12;
    Swift :: 13;
    PreserveMost :: 14;
    PreserveAll :: 15;
    AArch64VectorCall :: 16;
    SwiftAsync :: 17;
    AArch64SVEPCS :: 18;
    M68kRTD :: 19;
    PreserveNone :: 20;
    RISCVVectorCall :: 21;
    RISCVVLSCall_32 :: 22;
    RISCVVLSCall_64 :: 23;
    RISCVVLSCall_128 :: 24;
    RISCVVLSCall_256 :: 25;
    RISCVVLSCall_512 :: 26;
    RISCVVLSCall_1024 :: 27;
    RISCVVLSCall_2048 :: 28;
    RISCVVLSCall_4096 :: 29;
    RISCVVLSCall_8192 :: 30;
    RISCVVLSCall_16384 :: 31;
    RISCVVLSCall_32768 :: 32;
    RISCVVLSCall_65536 :: 33;
    Invalid :: 100;
    Unexposed :: 200;
}

CXTemplateArgumentKind :: enum Native_Unsigned_Enum {
    Null :: 0;
    Type :: 1;
    Declaration :: 2;
    NullPtr :: 3;
    Integral :: 4;
    Template :: 5;
    TemplateExpansion :: 6;
    Expression :: 7;
    Pack :: 8;
    Invalid :: 9;
}

CXTypeNullabilityKind :: enum Native_Unsigned_Enum {
    NonNull :: 0;
    Nullable :: 1;
    Unspecified :: 2;
    Invalid :: 3;
    NullableResult :: 4;
}

CXTypeLayoutError :: enum s32 {
    Invalid :: -1;
    Incomplete :: -2;
    Dependent :: -3;
    NotConstantSize :: -4;
    InvalidFieldName :: -5;
    Undeduced :: -6;
}

CXRefQualifierKind :: enum Native_Unsigned_Enum {
    None :: 0;
    LValue :: 1;
    RValue :: 2;
}

CX_CXXAccessSpecifier :: enum Native_Unsigned_Enum {
    CXXInvalidAccessSpecifier :: 0;
    CXXPublic :: 1;
    CXXProtected :: 2;
    CXXPrivate :: 3;
}

CX_StorageClass :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    None :: 1;
    Extern :: 2;
    Static :: 3;
    PrivateExtern :: 4;
    OpenCLWorkGroupLocal :: 5;
    Auto :: 6;
    Register :: 7;
}

CX_BinaryOperatorKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    PtrMemD :: 1;
    PtrMemI :: 2;
    Mul :: 3;
    Div :: 4;
    Rem :: 5;
    Add :: 6;
    Sub :: 7;
    Shl :: 8;
    Shr :: 9;
    Cmp :: 10;
    LT :: 11;
    GT :: 12;
    LE :: 13;
    GE :: 14;
    EQ :: 15;
    NE :: 16;
    And :: 17;
    Xor :: 18;
    Or :: 19;
    LAnd :: 20;
    LOr :: 21;
    Assign :: 22;
    MulAssign :: 23;
    DivAssign :: 24;
    RemAssign :: 25;
    AddAssign :: 26;
    SubAssign :: 27;
    ShlAssign :: 28;
    ShrAssign :: 29;
    AndAssign :: 30;
    XorAssign :: 31;
    OrAssign :: 32;
    Comma :: 33;
    LAST :: 33;
}

CXPrintingPolicy :: *void;

CXPrintingPolicyProperty :: enum Native_Unsigned_Enum {
    Indentation :: 0;
    SuppressSpecifiers :: 1;
    SuppressTagKeyword :: 2;
    IncludeTagDefinition :: 3;
    SuppressScope :: 4;
    SuppressUnwrittenScope :: 5;
    SuppressInitializers :: 6;
    ConstantArraySizeAsWritten :: 7;
    AnonymousTagLocations :: 8;
    SuppressStrongLifetime :: 9;
    SuppressLifetimeQualifiers :: 10;
    SuppressTemplateArgsInCXXConstructors :: 11;
    Bool :: 12;
    Restrict :: 13;
    Alignof :: 14;
    UnderscoreAlignof :: 15;
    UseVoidForZeroParams :: 16;
    TerseOutput :: 17;
    PolishForDeclaration :: 18;
    Half :: 19;
    MSWChar :: 20;
    IncludeNewlines :: 21;
    MSVCFormatting :: 22;
    ConstantsAsWritten :: 23;
    SuppressImplicitBase :: 24;
    FullyQualifiedName :: 25;
    LastProperty :: 25;
}

CXObjCPropertyAttrKind :: enum Native_Unsigned_Enum {
    noattr :: 0;
    readonly :: 1;
    getter :: 2;
    assign :: 4;
    readwrite :: 8;
    retain :: 16;
    copy :: 32;
    nonatomic :: 64;
    setter :: 128;
    atomic :: 256;
    weak :: 512;
    strong :: 1024;
    unsafe_unretained :: 2048;
    class :: 4096;
}

CXObjCDeclQualifierKind :: enum Native_Unsigned_Enum {
    None :: 0;
    In :: 1;
    Inout :: 2;
    Out :: 4;
    Bycopy :: 8;
    Byref :: 16;
    Oneway :: 32;
}

CXModule :: *void;

CXNameRefFlags :: enum_flags Native_Unsigned_Enum {
    WantQualifier :: 1;
    WantTemplateArgs :: 2;
    WantSinglePiece :: 4;
}

CXCompletionString :: *void;

CXCompletionResult :: struct {
    CursorKind: CXCursorKind;
    CompletionString: CXCompletionString;
}

CXCompletionChunkKind :: enum Native_Unsigned_Enum {
    Optional :: 0;
    TypedText :: 1;
    Text :: 2;
    Placeholder :: 3;
    Informative :: 4;
    CurrentParameter :: 5;
    LeftParen :: 6;
    RightParen :: 7;
    LeftBracket :: 8;
    RightBracket :: 9;
    LeftBrace :: 10;
    RightBrace :: 11;
    LeftAngle :: 12;
    RightAngle :: 13;
    Comma :: 14;
    ResultType :: 15;
    Colon :: 16;
    SemiColon :: 17;
    Equal :: 18;
    HorizontalSpace :: 19;
    VerticalSpace :: 20;
}

CXCodeCompleteResults :: struct {
    Results: *CXCompletionResult;
    NumResults: u32;
}

CXCodeComplete_Flags :: enum_flags Native_Unsigned_Enum {
    IncludeMacros :: 1;
    IncludeCodePatterns :: 2;
    IncludeBriefComments :: 4;
    SkipPreamble :: 8;
    IncludeCompletionsWithFixIts :: 16;
}

CXCompletionContext :: enum Native_Unsigned_Enum {
    Unexposed :: 0;
    AnyType :: 1;
    AnyValue :: 2;
    ObjCObjectValue :: 4;
    ObjCSelectorValue :: 8;
    CXXClassTypeValue :: 16;
    DotMemberAccess :: 32;
    ArrowMemberAccess :: 64;
    ObjCPropertyAccess :: 128;
    EnumTag :: 256;
    UnionTag :: 512;
    StructTag :: 1024;
    ClassTag :: 2048;
    Namespace :: 4096;
    NestedNameSpecifier :: 8192;
    ObjCInterface :: 16384;
    ObjCProtocol :: 32768;
    ObjCCategory :: 65536;
    ObjCInstanceMessage :: 131072;
    ObjCClassMessage :: 262144;
    ObjCSelectorName :: 524288;
    MacroName :: 1048576;
    NaturalLanguage :: 2097152;
    IncludedFile :: 4194304;
    Unknown :: 8388607;
}

CXInclusionVisitor :: #type (included_file: CXFile, inclusion_stack: *CXSourceLocation, include_len: u32, client_data: CXClientData) -> void #c_call;

CXVisitorResult :: enum Native_Unsigned_Enum {
    Break :: 0;
    Continue :: 1;
}

CXCursorAndRangeVisitor :: struct {
    context_: *void;
    visit: #type (arg0: *void, arg1: CXCursor, arg2: CXSourceRange) -> CXVisitorResult #c_call;
}

CXResult :: enum Native_Unsigned_Enum {
    Success :: 0;
    Invalid :: 1;
    VisitBreak :: 2;
}

CXIdxClientFile :: *void;

CXIdxClientEntity :: *void;

CXIdxClientContainer :: *void;

CXIdxClientASTFile :: *void;

CXIdxLoc :: struct {
    ptr_data: [2] *void;
    int_data: u32;
}

CXIdxIncludedFileInfo :: struct {
    hashLoc: CXIdxLoc;
    filename: *u8;
    file: CXFile;
    isImport: s32;
    isAngled: s32;
    isModuleImport: s32;
}

CXIdxImportedASTFileInfo :: struct {
    file: CXFile;
    module: CXModule;
    loc: CXIdxLoc;
    isImplicit: s32;
}

CXIdxEntityKind :: enum Native_Unsigned_Enum {
    Unexposed :: 0;
    Typedef :: 1;
    Function :: 2;
    Variable :: 3;
    Field :: 4;
    EnumConstant :: 5;
    ObjCClass :: 6;
    ObjCProtocol :: 7;
    ObjCCategory :: 8;
    ObjCInstanceMethod :: 9;
    ObjCClassMethod :: 10;
    ObjCProperty :: 11;
    ObjCIvar :: 12;
    Enum :: 13;
    Struct :: 14;
    Union :: 15;
    CXXClass :: 16;
    CXXNamespace :: 17;
    CXXNamespaceAlias :: 18;
    CXXStaticVariable :: 19;
    CXXStaticMethod :: 20;
    CXXInstanceMethod :: 21;
    CXXConstructor :: 22;
    CXXDestructor :: 23;
    CXXConversionFunction :: 24;
    CXXTypeAlias :: 25;
    CXXInterface :: 26;
    CXXConcept :: 27;
}

CXIdxEntityLanguage :: enum Native_Unsigned_Enum {
    None :: 0;
    C :: 1;
    ObjC :: 2;
    CXX :: 3;
    Swift :: 4;
}

CXIdxEntityCXXTemplateKind :: enum Native_Unsigned_Enum {
    NonTemplate :: 0;
    Template :: 1;
    TemplatePartialSpecialization :: 2;
    TemplateSpecialization :: 3;
}

CXIdxAttrKind :: enum Native_Unsigned_Enum {
    Unexposed :: 0;
    IBAction :: 1;
    IBOutlet :: 2;
    IBOutletCollection :: 3;
}

CXIdxAttrInfo :: struct {
    kind: CXIdxAttrKind;
    cursor: CXCursor;
    loc: CXIdxLoc;
}

CXIdxEntityInfo :: struct {
    kind: CXIdxEntityKind;
    templateKind: CXIdxEntityCXXTemplateKind;
    lang: CXIdxEntityLanguage;
    name: *u8;
    USR: *u8;
    cursor: CXCursor;
    attributes: **CXIdxAttrInfo;
    numAttributes: u32;
}

CXIdxContainerInfo :: struct {
    cursor: CXCursor;
}

CXIdxIBOutletCollectionAttrInfo :: struct {
    attrInfo: *CXIdxAttrInfo;
    objcClass: *CXIdxEntityInfo;
    classCursor: CXCursor;
    classLoc: CXIdxLoc;
}

CXIdxDeclInfoFlags :: enum_flags Native_Unsigned_Enum {
    Skipped :: 1;
}

CXIdxDeclInfo :: struct {
    entityInfo: *CXIdxEntityInfo;
    cursor: CXCursor;
    loc: CXIdxLoc;
    semanticContainer: *CXIdxContainerInfo;
    lexicalContainer: *CXIdxContainerInfo;
    isRedeclaration: s32;
    isDefinition: s32;
    isContainer: s32;
    declAsContainer: *CXIdxContainerInfo;
    isImplicit: s32;
    attributes: **CXIdxAttrInfo;
    numAttributes: u32;
    flags: u32;
}

CXIdxObjCContainerKind :: enum Native_Unsigned_Enum {
    ForwardRef :: 0;
    Interface :: 1;
    Implementation :: 2;
}

CXIdxObjCContainerDeclInfo :: struct {
    declInfo: *CXIdxDeclInfo;
    kind: CXIdxObjCContainerKind;
}

CXIdxBaseClassInfo :: struct {
    base: *CXIdxEntityInfo;
    cursor: CXCursor;
    loc: CXIdxLoc;
}

CXIdxObjCProtocolRefInfo :: struct {
    protocol: *CXIdxEntityInfo;
    cursor: CXCursor;
    loc: CXIdxLoc;
}

CXIdxObjCProtocolRefListInfo :: struct {
    protocols: **CXIdxObjCProtocolRefInfo;
    numProtocols: u32;
}

CXIdxObjCInterfaceDeclInfo :: struct {
    containerInfo: *CXIdxObjCContainerDeclInfo;
    superInfo: *CXIdxBaseClassInfo;
    protocols: *CXIdxObjCProtocolRefListInfo;
}

CXIdxObjCCategoryDeclInfo :: struct {
    containerInfo: *CXIdxObjCContainerDeclInfo;
    objcClass: *CXIdxEntityInfo;
    classCursor: CXCursor;
    classLoc: CXIdxLoc;
    protocols: *CXIdxObjCProtocolRefListInfo;
}

CXIdxObjCPropertyDeclInfo :: struct {
    declInfo: *CXIdxDeclInfo;
    getter: *CXIdxEntityInfo;
    setter: *CXIdxEntityInfo;
}

CXIdxCXXClassDeclInfo :: struct {
    declInfo: *CXIdxDeclInfo;
    bases: **CXIdxBaseClassInfo;
    numBases: u32;
}

CXIdxEntityRefKind :: enum Native_Unsigned_Enum {
    Direct :: 1;
    Implicit :: 2;
}

CXSymbolRole :: enum Native_Unsigned_Enum {
    None :: 0;
    Declaration :: 1;
    Definition :: 2;
    Reference :: 4;
    Read :: 8;
    Write :: 16;
    Call :: 32;
    Dynamic :: 64;
    AddressOf :: 128;
    Implicit :: 256;
}

CXIdxEntityRefInfo :: struct {
    kind: CXIdxEntityRefKind;
    cursor: CXCursor;
    loc: CXIdxLoc;
    referencedEntity: *CXIdxEntityInfo;
    parentEntity: *CXIdxEntityInfo;
    container: *CXIdxContainerInfo;
    role: CXSymbolRole;
}

IndexerCallbacks :: struct {
    abortQuery: #type (arg0: CXClientData, arg1: *void) -> s32 #c_call;
    diagnostic: #type (arg0: CXClientData, arg1: CXDiagnosticSet, arg2: *void) -> void #c_call;
    enteredMainFile: #type (arg0: CXClientData, arg1: CXFile, arg2: *void) -> CXIdxClientFile #c_call;
    ppIncludedFile: #type (arg0: CXClientData, arg1: *CXIdxIncludedFileInfo) -> CXIdxClientFile #c_call;
    importedASTFile: #type (arg0: CXClientData, arg1: *CXIdxImportedASTFileInfo) -> CXIdxClientASTFile #c_call;
    startedTranslationUnit: #type (arg0: CXClientData, arg1: *void) -> CXIdxClientContainer #c_call;
    indexDeclaration: #type (arg0: CXClientData, arg1: *CXIdxDeclInfo) -> void #c_call;
    indexEntityReference: #type (arg0: CXClientData, arg1: *CXIdxEntityRefInfo) -> void #c_call;
}

CXIndexAction :: *void;

CXIndexOptFlags :: enum_flags Native_Unsigned_Enum {
    None :: 0;
    SuppressRedundantRefs :: 1;
    IndexFunctionLocalSymbols :: 2;
    IndexImplicitTemplateInstantiations :: 4;
    SuppressWarnings :: 8;
    SkipParsedBodiesInSession :: 16;
}

CXFieldVisitor :: #type (C: CXCursor, client_data: CXClientData) -> CXVisitorResult #c_call;

CXBinaryOperatorKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    PtrMemD :: 1;
    PtrMemI :: 2;
    Mul :: 3;
    Div :: 4;
    Rem :: 5;
    Add :: 6;
    Sub :: 7;
    Shl :: 8;
    Shr :: 9;
    Cmp :: 10;
    LT :: 11;
    GT :: 12;
    LE :: 13;
    GE :: 14;
    EQ :: 15;
    NE :: 16;
    And :: 17;
    Xor :: 18;
    Or :: 19;
    LAnd :: 20;
    LOr :: 21;
    Assign :: 22;
    MulAssign :: 23;
    DivAssign :: 24;
    RemAssign :: 25;
    AddAssign :: 26;
    SubAssign :: 27;
    ShlAssign :: 28;
    ShrAssign :: 29;
    AndAssign :: 30;
    XorAssign :: 31;
    OrAssign :: 32;
    Comma :: 33;
    Last :: 33;
}

CXUnaryOperatorKind :: enum Native_Unsigned_Enum {
    Invalid :: 0;
    PostInc :: 1;
    PostDec :: 2;
    PreInc :: 3;
    PreDec :: 4;
    AddrOf :: 5;
    Deref :: 6;
    Plus :: 7;
    Minus :: 8;
    Not :: 9;
    LNot :: 10;
    Real :: 11;
    Imag :: 12;
    Extension :: 13;
    Coawait :: 14;
    Last :: 14;
}

CXRemapping :: *void;

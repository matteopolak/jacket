@protocol QualifiedProtocol
- (int)reading;
@end
@protocol SecondProtocol
@end
__attribute__((objc_root_class))
@interface QualifiedRoot
@end
@interface QualifiedHolder : QualifiedRoot
- (id<QualifiedProtocol>)first;
- (QualifiedRoot<QualifiedProtocol> *)second;
- (void)take:(id<QualifiedProtocol>)value;
- (id<QualifiedProtocol, SecondProtocol>)both;
@end
@interface QualifiedList<T> : QualifiedRoot
- (T)item;
@end
@interface QualifiedUser : QualifiedRoot
- (QualifiedList<id<QualifiedProtocol>> *)items;
@end

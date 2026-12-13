// The default names an instance of a polymorphic struct declared in the parameters' body.
#module_parameters (Backend: $B/interface Backend_Contract = Backend_Contract(u8, u16))() {
    Backend_Contract :: struct(Item: Type, Size: Type) {
        measure :: (item: Item) -> Size {
            return 0;
        }
    }
}

item_bytes :: () -> int {
    return size_of(Backend.Item);
}

measured :: (item: Backend.Item) -> Backend.Size {
    return Backend.measure(item);
}

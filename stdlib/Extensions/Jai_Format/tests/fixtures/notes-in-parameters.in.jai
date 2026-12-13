f :: (a: int, b := 1 @hidden ) {}
g :: (a: int,
  b := 1 @hidden
) {}
h :: (a := 1 @hidden, b := 2) {}
j :: (a: int, b := 1 #deprecated "use a" ) {}
k :: (a: int, b := 1 #deprecated ) {}
l :: (a: int,
  b := 1 #deprecated "use a" @hidden
) {}

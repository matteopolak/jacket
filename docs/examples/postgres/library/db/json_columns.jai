Book_Details :: struct {
    pages: int;
    tags: [] string;
}

Json_Columns :: Pg.Json_Column.[
    .{ column = "books.details", type = Book_Details },
];

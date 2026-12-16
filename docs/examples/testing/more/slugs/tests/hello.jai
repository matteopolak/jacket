#import "Basic";
#import "slugs";

main :: () {
    slug := slugify("Hello, Golden World");
    defer free(slug);
    print("%\n", slug);
}

//= stdout
//| hello-golden-world

class Shape {
public:
    Shape();
    virtual ~Shape();
    virtual float area() const = 0;
};

class Square {
public:
    Square();
};

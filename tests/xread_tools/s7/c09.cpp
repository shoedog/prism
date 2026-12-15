template<class T>int f(T o,T q){T x{},y{};(o ? x : y) = q;return 0;}struct K{K&operator=(const K&);explicit operator bool();};int g(){K k;return f(k,k)+f(1,2);}

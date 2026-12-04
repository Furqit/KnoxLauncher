Loader jars are built at test time with the `zip` crate so each test can choose
its own manifest version and hash. Workshop and `.leaf/lib` trees are created in
temporary directories.

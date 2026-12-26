// A link to the other language, next to the search.
(() => {
  const german = document.documentElement.lang === "de";
  // path_to_root is set by mdBook on every page
  const root = typeof path_to_root === "string" ? path_to_root : "";
  const link = Object.assign(document.createElement("a"), {
    href: root + (german ? "../index.html" : "de/index.html"),
    textContent: german ? "English" : "Deutsch",
    lang: german ? "en" : "de",
    className: "language",
  });
  document.querySelector(".right-buttons")?.prepend(link);
})();

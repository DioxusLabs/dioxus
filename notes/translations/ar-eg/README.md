<p>
    <p align="center" >
      <!-- <img src="../../header-light-updated.svg#gh-light-mode-only" >
      <img src="../../header-dark-updated.svg#gh-dark-mode-only" > -->
      <!-- <a href="https://dioxuslabs.com">
          <img src="../../flat-splash.avif">
      </a> -->
      <img src="../../splash-header-darkmode.svg#gh-dark-mode-only" style="width: 80%; height: auto;">
      <img src="../../splash-header.svg#gh-light-mode-only" style="width: 80%; height: auto;">
      <!-- <img src="../../image-splash.avif"> -->
      <br>
    </p>
</p>
<div align="center">
  <!-- Crates version -->
  <a href="https://crates.io/crates/dioxus">
    <img src="https://img.shields.io/crates/v/dioxus.svg?style=flat-square"
    alt="Crates.io version" />
  </a>
  <!-- Downloads -->
  <a href="https://crates.io/crates/dioxus">
    <img src="https://img.shields.io/crates/d/dioxus.svg?style=flat-square"
      alt="Download" />
  </a>
  <!-- docs -->
  <a href="https://docs.rs/dioxus">
    <img src="https://img.shields.io/badge/docs-latest-blue.svg?style=flat-square"
      alt="docs.rs docs" />
  </a>
  <!-- CI -->
  <a href="https://github.com/jkelleyrtp/dioxus/actions">
    <img src="https://github.com/dioxuslabs/dioxus/actions/workflows/main.yml/badge.svg"
      alt="CI status" />
  </a>

  <!--Awesome -->
  <a href="https://dioxuslabs.com/awesome">
    <img src="https://cdn.rawgit.com/sindresorhus/awesome/d7305f38d29fed78fa85652e3a63e154dd8e8829/media/badge.svg" alt="Awesome Page" />
  </a>
  <!-- Discord -->
  <a href="https://discord.gg/XgGxMSkvUM">
    <img src="https://img.shields.io/discord/899851952891002890.svg?logo=discord&style=flat-square" alt="Discord Link" />
  </a>
</div>

<div align="center">
  <h3>
    <a href="https://dioxuslabs.com"> الموقع </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/tree/main/examples"> الأمثلة </a>
    <span> | </span>
    <a href="https://dioxuslabs.com/learn/0.7/tutorial"> الدرس التعليمي </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/zh-cn/README.md"> 中文 </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/pt-br/README.md"> PT-BR </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/ja-jp/README.md"> 日本語 </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/tr-tr"> Türkçe </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/ko-kr"> 한국어 </a>
    <span> | </span>
    <a href="https://github.com/DioxusLabs/dioxus/blob/main/notes/translations/ar-eg/README.md"> العربية </a>
  </h3>
</div>
<br>
<!-- <p align="center">
  <a href="https://github.com/DioxusLabs/dioxus/releases/tag/v0.7.0">✨ Dioxus 0.7 is out!!! ✨</a>
</p> -->
<br>


<div dir="rtl">

ابنِ تطبيقات للويب وسطح المكتب والهاتف المحمول وغيرها من قاعدة شيفرة (codebase) واحدة. جاهز للعمل دون أي إعدادات (zero-config)، وإعادة تحميل فورية مدمجة (hot-reloading)، وإدارة حالة (state management) قائمة على الإشارات (signals). أضف وظائف الواجهة الخلفية (backend) عبر دوال الخادم (Server Functions)، وحزِّم تطبيقك بأداة سطر الأوامر (CLI) الخاصة بنا.

</div>

```rust
fn app() -> Element {
    let mut count = use_signal(|| 0);

    rsx! {
        h1 { "High-Five counter: {count}" }
        button { onclick: move |_| count += 1, "Up high!" }
        button { onclick: move |_| count -= 1, "Down low!" }
    }
}
```

<div dir="rtl">

## ⭐️ ميزات فريدة:

- تطبيقات متعددة المنصات في ثلاثة أسطر من الشيفرة (الويب، وسطح المكتب، والهاتف المحمول، والخادم، وغيرها)
- [إدارة حالة سهلة الاستخدام](https://dioxuslabs.com/blog/release-050) تجمع أفضل ما في React وSolid وSvelte
- إطار عمل ويب متكامل (fullstack) مدمج، غني بالميزات، وآمن الأنواع (type-safe)
- أداة تحزيم (bundler) مدمجة للنشر على الويب وmacOS وLinux وWindows
- ترقيع فوري لشيفرة Rust في أقل من ثانية (hot-patching) وإعادة تحميل فورية للأصول (assets)
- والمزيد! [خذ جولة في Dioxus](https://dioxuslabs.com/learn/0.7/).

## إعادة تحميل فورية

بأمر واحد، `dx serve`، يعمل تطبيقك. عدِّل الترميز (markup) والأنماط، وشاهد التغييرات خلال أجزاء من الثانية. استخدم الأمر التجريبي `dx serve --hotpatch` لتحديث شيفرة Rust أثناء التشغيل.

</div>

<div align="center">
  <img src="https://raw.githubusercontent.com/DioxusLabs/screenshots/refs/heads/main/blitz/hotreload-video.webp">
  <!-- <video src="https://private-user-images.githubusercontent.com/10237910/386919031-6da371d5-3340-46da-84ff-628216851ba6.mov" width="500"></video> -->
  <!-- <video src="https://private-user-images.githubusercontent.com/10237910/386919031-6da371d5-3340-46da-84ff-628216851ba6.mov" width="500"></video> -->
</div>

<div dir="rtl">

## ابنِ تطبيقات جميلة

تُنسَّق تطبيقات Dioxus باستخدام HTML وCSS. استخدم دعم TailwindCSS المدمج أو حمِّل مكتبة CSS المفضلة لديك. واستدعِ الشيفرة الأصلية (native) بسهولة (objective-c وJNI وWeb-Sys) لتحصل على إحساس أصلي متقن.

</div>

<div align="center">
  <img src="../../ebou2.avif">
</div>

<div dir="rtl">

## تطبيقات متكاملة (fullstack) بحق

يتكامل Dioxus تكاملًا عميقًا مع [axum](https://github.com/tokio-rs/axum) ليوفر قدرات متكاملة قوية للعميل والخادم معًا. اختر من مجموعة واسعة من الأدوات الجاهزة المدمجة، مثل WebSockets وSSE والبث (Streaming) ورفع الملفات وتنزيلها والتصيير من جانب الخادم (Server-Side-Rendering) والنماذج والبرمجيات الوسيطة (Middleware) وإعادة التحميل الفورية، أو خصِّص كل شيء بنفسك وادمج الواجهة الخلفية الحالية المبنية بـ axum.

</div>

<div align="center">
  <img src="../../fullstack-websockets.avif" width="700">
</div>

<div dir="rtl">

## مُصيِّر أصلي تجريبي

صيِّر واجهتك باستخدام web-sys أو webview أو التصيير من جانب الخادم أو liveview، أو حتى بالمُصيِّر (renderer) التجريبي المبني على WGPU. ضمِّن Dioxus داخل Bevy أو WGPU، أو شغِّله حتى على Linux المدمج (embedded Linux)!

</div>

<div align="center">
  <img src="https://raw.githubusercontent.com/DioxusLabs/screenshots/refs/heads/main/blitz/native-blitz-wgpu.webp">
</div>

<div dir="rtl">

## مكونات أساسية رسمية

ابدأ بسرعة مع مجموعة كاملة من المكونات الأساسية (primitives) المستوحاة من shadcn/ui وRadix-Primitives.

</div>

<div align="center">
  <img src="https://raw.githubusercontent.com/DioxusLabs/screenshots/refs/heads/main/blitz/dioxus-components.webp" width="700">
</div>

<div dir="rtl">

## دعم من الدرجة الأولى لنظامي Android وiOS

Dioxus أسرع طريقة لبناء تطبيقات أصلية للهاتف المحمول باستخدام Rust. شغِّل `dx serve --platform android` فقط، وسيعمل تطبيقك في محاكٍ أو على جهاز حقيقي خلال ثوانٍ. واستدعِ JNI وواجهات برمجة التطبيقات الأصلية (Native APIs) مباشرة.

</div>

<div align="center">
  <img src="../../android_and_ios2.avif" width="500">
</div>

<div dir="rtl">

## حزِّم تطبيقك للويب وسطح المكتب والهاتف المحمول

شغِّل `dx bundle` فقط، وسيُبنى تطبيقك ويُحزَّم مع أقصى قدر من التحسينات. وعلى الويب، استفد من [توليد ملفات `.avif` وضغط `.wasm` والتصغير (minification)](https://dioxuslabs.com/learn/0.7/tutorial/assets) وغير ذلك. ابنِ تطبيقات ويب يقل حجمها عن [50kb](https://github.com/ealmloff/tiny-dioxus/)، وتطبيقات لسطح المكتب والهاتف المحمول يقل حجمها عن 5mb.

</div>

<div align="center">
  <img src="../../bundle.gif">
</div>

<div dir="rtl">

## توثيق رائع

بذلنا جهدًا كبيرًا في بناء توثيق واضح وسهل القراءة وشامل. جميع عناصر HTML ومستمعي الأحداث (listeners) موثقة بتوثيق MDN، ويخضع موقع التوثيق للتكامل المستمر (CI) مع Dioxus نفسه لضمان أن يبقى التوثيق محدَّثًا دائمًا. اطلع على [موقع Dioxus](https://dioxuslabs.com/learn/0.7/) للأدلة والمراجع والوصفات والمزيد. معلومة طريفة: نستخدم موقع Dioxus ميدانَ اختبار لميزات Dioxus الجديدة - [ألقِ نظرة عليه!](https://github.com/dioxusLabs/docsite)

</div>

<div align="center">
  <img src="../../docs.avif">
</div>

<div dir="rtl">

## المجتمع

Dioxus مشروع يقوده المجتمع، وله مجتمع نشط جدًا على [Discord](https://discord.gg/XgGxMSkvUM) و[GitHub](https://github.com/DioxusLabs/dioxus/issues). نرحب دائمًا بالمساعدة، ويسعدنا أن نجيب عن الأسئلة ونساعدك على البدء. [حزمة SDK الخاصة بنا](https://github.com/DioxusLabs/dioxus-std) يديرها المجتمع، ولدينا أيضًا [منظمة على GitHub](https://github.com/dioxus-community/) لأفضل حزم (crates) Dioxus التي تحصل على ترقيات ودعم مجانًا.

</div>

<div align="center">
  <img src="../../dioxus-community.avif">
</div>

<div dir="rtl">

## فريق أساسي متفرغ

تحول Dioxus من مشروع جانبي إلى فريق صغير من المهندسين المتفرغين. وبفضل الدعم السخي من FutureWei وSatellite.im وبرنامج GitHub Accelerator، نستطيع العمل على Dioxus بدوام كامل. هدفنا على المدى الطويل أن يصبح Dioxus مكتفيًا ذاتيًا عبر تقديم أدوات مدفوعة عالية الجودة للمؤسسات. إذا كانت شركتك مهتمة باعتماد Dioxus وترغب في العمل معنا، فتواصل معنا!

## المنصات المدعومة

</div>

<div align="center" dir="rtl">
  <table style="width:100%">
    <tr>
      <td>
      <b>الويب</b>
      </td>
      <td>
        <ul>
          <li>التصيير مباشرة إلى DOM باستخدام WebAssembly</li>
          <li>التصيير المسبق عبر SSR ثم الإماهة (rehydrate) على العميل</li>
          <li>تطبيق "hello world" بسيط بحجم 50kb تقريبًا، يماثل React</li>
          <li>خادم تطوير مدمج وإعادة تحميل فورية لتطوير سريع</li>
        </ul>
      </td>
    </tr>
    <tr>
      <td>
      <b>سطح المكتب</b>
      </td>
      <td>
        <ul>
          <li>التصيير باستخدام Webview أو - تجريبيًا - باستخدام WGPU أو <a href="https://freyaui.dev">Freya</a> (Skia) </li>
          <li>بلا أي إعدادات. نفِّذ `cargo run` أو `dx serve` فقط لبناء تطبيقك </li>
          <li>دعم كامل للوصول إلى النظام الأصلي دون IPC </li>
          <li>يدعم macOS وLinux وWindows. ملفات تنفيذية محمولة أصغر من 3mb </li>
        </ul>
      </td>
    </tr>
    <tr>
      <td>
      <b>الهاتف المحمول</b>
      </td>
      <td>
        <ul>
          <li>التصيير باستخدام Webview أو - تجريبيًا - باستخدام WGPU أو Skia </li>
          <li>بناء ملفات .ipa و.apk لنظامي iOS وAndroid </li>
          <li>استدعاء Java وObjective-C مباشرة بأقل عبء ممكن</li>
          <li>من "hello world" إلى التشغيل على الجهاز خلال ثوانٍ</li>
        </ul>
      </td>
    </tr>
    <tr>
      <td>
      <b>التصيير من جانب الخادم</b>
      </td>
      <td>
        <ul>
          <li>Suspense والإماهة (hydration) والتصيير من جانب الخادم</li>
          <li>أضف وظائف الواجهة الخلفية بسرعة عبر دوال الخادم</li>
          <li>تكاملات للمستخرجات (extractors) والبرمجيات الوسيطة والتوجيه (routing)</li>
          <li>توليد المواقع الثابتة (static-site generation) وإعادة التوليد التدريجي</li>
        </ul>
      </td>
    </tr>
  </table>
</div>

<div dir="rtl">

## تشغيل الأمثلة

> تستهدف الأمثلة في الفرع الرئيسي (main) لهذا المستودع نسخة git من dioxus ومن أداة CLI. إذا كنت تبحث عن أمثلة تعمل مع أحدث إصدار مستقر من dioxus، فاطلع على [الفرع 0.6](https://github.com/DioxusLabs/dioxus/tree/v0.6/examples).

يمكن تشغيل الأمثلة الموجودة في المستوى الأعلى من هذا المستودع بالأمر:

</div>

```sh
cargo run --example <example>
```

<div dir="rtl">

ومع ذلك، ننصحك بتنزيل dioxus-cli لتجربة ميزات مثل إعادة التحميل الفورية. لتثبيت أحدث نسخة تنفيذية جاهزة من CLI، يمكنك استخدام cargo binstall.

</div>

```sh
curl -fsSL https://dioxuslabs.com/install.sh | bash
```

<div dir="rtl">

إذا كانت نسخة CLI هذه قديمة، يمكنك تثبيتها مباشرة من git أو عبر cargo-binstall

</div>

```sh
cargo install --git https://github.com/DioxusLabs/dioxus dioxus-cli --locked
```

<div dir="rtl">

ومع CLI، يمكنك أيضًا تشغيل الأمثلة على منصة الويب. ستحتاج إلى تعطيل ميزة سطح المكتب الافتراضية وتفعيل ميزة الويب بهذا الأمر:

</div>

```sh
dx serve --example <example> --platform web -- --no-default-features
```

<div dir="rtl">

## المساهمة

- اطلع على [قسم المساهمة](https://dioxuslabs.com/learn/0.7/beyond/contributing) في الموقع.
- أبلغ عن المشكلات في [متتبع المشكلات](https://github.com/dioxuslabs/dioxus/issues) لدينا.
- [انضم](https://discord.gg/XgGxMSkvUM) إلى Discord واطرح أسئلتك!

</div>

<a href="https://github.com/dioxuslabs/dioxus/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=dioxuslabs/dioxus&max=30&columns=10" />
</a>

<div dir="rtl">

## الترخيص

هذا المشروع مرخص إما بموجب [رخصة MIT][mit license] أو [رخصة Apache-2][apache-2 license].

ما لم تصرِّح بخلاف ذلك، فإن أي مساهمة تقدمها عن قصد لإدراجها في Dioxus تكون مرخصة بموجب MIT أو Apache-2، دون أي شروط أو أحكام إضافية.

</div>

[apache-2 license]: https://github.com/DioxusLabs/dioxus/blob/master/LICENSE-APACHE
[mit license]: https://github.com/DioxusLabs/dioxus/blob/master/LICENSE-MIT

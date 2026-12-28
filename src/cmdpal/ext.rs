//! Third-party extensions of Command Palette: the packages that declare the
//! `com.microsoft.commandpalette` app extension serve WinRT objects from their own process. They are
//! asked from one thread of their own, so a slow or hung extension never stops the palette; it only
//! receives plain data, and names the commands by number.
use super::sdk::*;
use crate::app::log_err;
use std::{collections::HashMap, sync::mpsc};
use windows::{
    ApplicationModel::AppExtensions::AppExtensionCatalog,
    Foundation::IPropertyValue,
    Win32::{Foundation::*, System::{Com::*, Threading::SetEvent}},
};
use windows_collections::IMapView;
use windows_core::{Array, IInspectable, Interface, HSTRING, Ref, Result, implement};
use windows_future::IAsyncAction;

const MOST: usize = 500;
pub const POWERTOYS: &str = "Microsoft.PowerToys.";

/// One extension installed: what its package says.
#[derive(Clone, Debug)]
pub struct Installed {
    /// As Command Palette names it in its settings.
    pub id: String,
    pub name: String,
    pub classes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub handle: u32,
    /// The command's own id, for pins and aliases.
    pub id: String,
    pub title: String,
    pub sub: String,
    /// A glyph of the icon font, or a path or address of a picture.
    pub icon: String,
    pub name: String,
    /// (name, handle) of the commands of its menu.
    pub more: Vec<(String, u32)>,
}

#[derive(Clone, Debug)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub commands: Vec<Entry>,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub handle: u32,
    pub title: String,
    pub placeholder: String,
    /// The extension filters what is typed; else the palette does.
    pub dynamic: bool,
    pub loading: bool,
    pub items: Vec<Entry>,
    /// The text of a content page.
    pub text: String,
}

/// What a command asks of the palette once run.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Dismiss,
    GoHome,
    GoBack,
    Hide,
    KeepOpen,
    Toast(String, Box<Outcome>),
    Confirm { question: String, handle: u32 },
}

#[derive(Clone, Debug)]
pub enum Reply {
    Providers(Vec<Provider>),
    /// A page to show, or one already shown that changed.
    Page(Page),
    Done(Outcome),
    Status(String),
}

pub enum Request {
    Load(Vec<String>),
    /// Runs a command, or opens it if it is a page.
    Run(u32),
    Search(u32, String),
    /// A page said its items changed.
    Changed(u32),
}

/// The properties of an app extension are sets of sets; a string is one of their values.
fn value(set: &IMapView<HSTRING, IInspectable>, name: &str) -> Option<IInspectable> {
    set.Lookup(&name.into()).ok()
}

fn set(object: &IInspectable) -> Option<IMapView<HSTRING, IInspectable>> {
    object.cast::<IMapView<HSTRING, IInspectable>>().ok().or_else(|| object.cast::<windows_collections::IMap<HSTRING, IInspectable>>().ok()?.GetView().ok())
}

/// `CmdPalProvider/Activation/CreateInstance/@ClassId`, once or as a list.
fn classes(properties: &IMapView<HSTRING, IInspectable>) -> Vec<String> {
    let find = || {
        let provider = set(&value(properties, "CmdPalProvider")?)?;
        let activation = set(&value(&provider, "Activation")?)?;
        value(&activation, "CreateInstance")
    };
    let Some(instance) = find() else { return vec![] };
    let class = |o: &IInspectable| value(&set(o)?, "@ClassId")?.cast::<IPropertyValue>().ok()?.GetString().ok().map(|s| s.to_string_lossy());
    if let Some(one) = class(&instance) {
        return vec![one];
    }
    let mut many = Array::new();
    match instance.cast::<IPropertyValue>().and_then(|p| p.GetInspectableArray(&mut many)) {
        Ok(()) => many.iter().flatten().filter_map(class).collect(),
        Err(_) => vec![],
    }
}

/// The extensions installed, without starting any.
pub fn installed() -> Result<Vec<Installed>> {
    let found = AppExtensionCatalog::Open(&"com.microsoft.commandpalette".into())?.FindAllAsync()?.join()?;
    let mut out = vec![];
    for extension in found {
        let read = || -> Result<Installed> {
            let app = extension.AppInfo()?.AppUserModelId()?.to_string_lossy();
            let properties = extension.GetExtensionPropertiesAsync()?.join()?;
            let properties = properties.cast::<windows_collections::IMap<HSTRING, IInspectable>>()?.GetView()?;
            Ok(Installed { id: format!("{app}!{}", extension.Id()?.to_string_lossy()), name: extension.DisplayName()?.to_string_lossy(), classes: classes(&properties) })
        };
        match read() {
            Ok(i) if !i.classes.is_empty() => out.push(i),
            Ok(_) => {}
            Err(e) => log_err("read an extension", Err(e)),
        }
    }
    Ok(out)
}

/// An extension hears here about the palette.
#[implement(IExtensionHost)]
struct HostObject(Outbox);

impl IExtensionHost_Impl for HostObject_Impl {
    fn ShowStatus(&self, message: Ref<IStatusMessage>, _: StatusContext) -> Result<IAsyncAction> {
        if let Some(text) = message.as_ref().and_then(|m| m.Message().ok()) {
            self.0.send(Reply::Status(text.to_string_lossy()));
        }
        Ok(IAsyncAction::ready(Ok(())))
    }
    fn HideStatus(&self, _: Ref<IStatusMessage>) -> Result<IAsyncAction> {
        self.0.send(Reply::Status(String::new()));
        Ok(IAsyncAction::ready(Ok(())))
    }
    fn LogMessage(&self, message: Ref<ILogMessage>) -> Result<IAsyncAction> {
        if let Some(text) = message.as_ref().and_then(|m| m.Message().ok()) {
            log_err("extension", Err::<(), _>(text.to_string_lossy()));
        }
        Ok(IAsyncAction::ready(Ok(())))
    }
}

/// Replies to the palette, waking its window.
#[derive(Clone)]
pub struct Outbox {
    pub replies: mpsc::Sender<Reply>,
    /// The event's handle, or 0.
    pub wake: usize,
}

impl Outbox {
    pub fn send(&self, reply: Reply) {
        let _ = self.replies.send(reply);
        if self.wake != 0 {
            let _ = unsafe { SetEvent(HANDLE(self.wake as *mut _)) };
        }
    }
}

fn text(s: Result<HSTRING>) -> String {
    s.map(|s| s.to_string_lossy()).unwrap_or_default()
}

fn icon(info: Result<IIconInfo>) -> String {
    text(info.and_then(|i| i.Dark()).and_then(|d| d.Icon()))
}

enum Target {
    Command(ICommand),
    /// A page already open, watched for changes while it is kept.
    Page(ICommand, #[allow(dead_code)] Option<windows_core::EventRevoker>),
}

/// The objects of the extensions, by number.
pub struct Objects {
    out: Outbox,
    /// Where a page's "my items changed" goes.
    requests: mpsc::Sender<Request>,
    table: HashMap<u32, Target>,
    next: u32,
}

impl Objects {
    pub fn new(out: Outbox, requests: mpsc::Sender<Request>) -> Self {
        Self { out, requests, table: HashMap::new(), next: 0 }
    }

    fn keep(&mut self, command: ICommand) -> u32 {
        self.next += 1;
        self.table.insert(self.next, Target::Command(command));
        self.next
    }

    fn entry(&mut self, item: &ICommandItem) -> Option<Entry> {
        let command = item.Command().ok()?;
        let mut more = vec![];
        for context in item.MoreCommands().iter().flat_map(|a| a.iter().flatten()).take(20) {
            // Separators are not commands.
            let Ok(context) = context.cast::<ICommandContextItem>() else { continue };
            let Ok(item) = context.cast::<ICommandItem>() else { continue };
            let Ok(command) = item.Command() else { continue };
            let name = Some(text(item.Title())).filter(|t| !t.is_empty()).unwrap_or_else(|| text(command.Name()));
            let handle = self.keep(command);
            more.push((name, handle));
        }
        let name = text(command.Name());
        let title = Some(text(item.Title())).filter(|t| !t.is_empty()).unwrap_or_else(|| name.clone());
        let picture = Some(icon(item.Icon())).filter(|i| !i.is_empty()).unwrap_or_else(|| icon(command.Icon()));
        let id = text(command.Id());
        Some(Entry { handle: self.keep(command), id, title, sub: text(item.Subtitle()), icon: picture, name, more })
    }

    pub fn provider(&mut self, provider: &ICommandProvider, id: String, name: &str) -> Result<Provider> {
        let host: IExtensionHost = HostObject(self.out.clone()).into();
        log_err("greet the extension", provider.InitializeWithHost(&host));
        let commands = provider.TopLevelCommands()?.iter().flatten().take(MOST).filter_map(|c| self.entry(c)).collect();
        let own = text(provider.DisplayName());
        Ok(Provider { id, name: if own.is_empty() { name.into() } else { own }, commands })
    }

    fn page(&mut self, handle: u32, page: &ICommand) -> Result<Page> {
        let mut out = Page { handle, ..Default::default() };
        if let Ok(shown) = page.cast::<IPage>() {
            out.title = text(shown.Title());
            out.loading = shown.IsLoading().unwrap_or(false);
        }
        if let Ok(list) = page.cast::<IListPage>() {
            out.placeholder = text(list.PlaceholderText());
            out.dynamic = page.cast::<IDynamicListPage>().is_ok();
            for item in list.GetItems()?.iter().flatten().take(MOST) {
                if let Some(entry) = item.cast::<ICommandItem>().ok().and_then(|i| self.entry(&i)) {
                    out.items.push(entry);
                }
            }
        } else if let Ok(content) = page.cast::<IContentPage>() {
            for part in content.GetContent()?.iter().flatten() {
                let body = part.cast::<IMarkdownContent>().and_then(|m| m.Body()).or_else(|_| part.cast::<IPlainTextContent>().and_then(|p| p.Text()));
                // Forms and trees are not drawn.
                if let Ok(body) = body {
                    out.text += &body.to_string_lossy();
                    out.text.push('\n');
                }
            }
        }
        Ok(out)
    }

    fn outcome(&mut self, result: ICommandResult) -> Result<Option<Outcome>> {
        let kind = result.Kind()?;
        Ok(Some(match kind {
            CommandResultKind::Dismiss => Outcome::Dismiss,
            CommandResultKind::GoHome => Outcome::GoHome,
            CommandResultKind::GoBack => Outcome::GoBack,
            CommandResultKind::Hide => Outcome::Hide,
            CommandResultKind::ShowToast => {
                let toast = result.Args()?.cast::<IToastArgs>()?;
                let next = match toast.Result() {
                    Ok(r) => self.outcome(r)?,
                    Err(_) => None,
                };
                Outcome::Toast(text(toast.Message()), Box::new(next.unwrap_or(Outcome::Dismiss)))
            }
            CommandResultKind::Confirm => {
                let ask = result.Args()?.cast::<IConfirmationArgs>()?;
                let question = format!("{}\n{}", text(ask.Title()), text(ask.Description()));
                Outcome::Confirm { question, handle: self.keep(ask.PrimaryCommand()?) }
            }
            // Going to a page by its id needs the provider to make it; few extensions use it.
            _ => Outcome::KeepOpen,
        }))
    }

    /// Opens `handle` as a page or invokes it.
    pub fn run(&mut self, handle: u32) -> Result<()> {
        let Some(Target::Command(command) | Target::Page(command, _)) = self.table.get(&handle) else { return Ok(()) };
        let command = command.clone();
        // So that what the extension opens may come to the front.
        let _ = unsafe { CoAllowSetForegroundWindow(&command, None) };
        if command.cast::<IPage>().is_ok() {
            let requests = self.requests.clone();
            let changed = command.cast::<INotifyItemsChanged>().and_then(|n| {
                n.ItemsChanged(move |_, _| {
                    let _ = requests.send(Request::Changed(handle));
                })
            });
            self.table.insert(handle, Target::Page(command.clone(), changed.ok()));
            let page = self.page(handle, &command)?;
            self.out.send(Reply::Page(page));
        } else {
            let result = command.cast::<IInvokableCommand>()?.Invoke(None::<&IInspectable>)?;
            if let Some(outcome) = self.outcome(result)? {
                self.out.send(Reply::Done(outcome));
            }
        }
        Ok(())
    }

    pub fn serve(&mut self, request: Request) -> Result<()> {
        match request {
            Request::Run(handle) => self.run(handle),
            Request::Search(handle, query) => {
                let Some(Target::Page(page, _)) = self.table.get(&handle) else { return Ok(()) };
                let page = page.clone();
                page.cast::<IDynamicListPage>()?.SetSearchText(&query.into())?;
                let page = self.page(handle, &page)?;
                self.out.send(Reply::Page(page));
                Ok(())
            }
            Request::Changed(handle) => {
                let Some(Target::Page(page, _)) = self.table.get(&handle) else { return Ok(()) };
                let page = page.clone();
                let page = self.page(handle, &page)?;
                self.out.send(Reply::Page(page));
                Ok(())
            }
            Request::Load(disabled) => {
                self.table.clear();
                let mut providers = vec![];
                // PowerToys' own extension would repeat our PowerToys page, and starting it starts PowerToys' program.
                for extension in installed()?.into_iter().filter(|e| !disabled.contains(&e.id) && !e.id.starts_with(POWERTOYS)) {
                    for class in &extension.classes {
                        match self.start(&extension, class) {
                            Ok(p) => providers.push(p),
                            Err(e) => log_err("start an extension", Err(e)),
                        }
                    }
                    // What answered already is shown while the rest start.
                    self.out.send(Reply::Providers(providers.clone()));
                }
                Ok(())
            }
        }
    }

    fn start(&mut self, extension: &Installed, class: &str) -> Result<Provider> {
        let clsid = windows_core::GUID::try_from(class.trim_matches(['{', '}'])).map_err(|_| windows_core::Error::from(E_INVALIDARG))?;
        let object: IExtension = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }?;
        let provider: ICommandProvider = object.GetProvider(ProviderType::Commands)?.cast()?;
        self.provider(&provider, extension.id.clone(), &extension.name)
    }
}

/// Starts the thread that talks to the extensions. It lives as long as the sender.
pub fn start(out: Outbox) -> mpsc::Sender<Request> {
    let (sender, requests) = mpsc::channel();
    let again = sender.clone();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut objects = Objects::new(out, again);
        for request in requests {
            log_err("ask an extension", objects.serve(request));
        }
    });
    sender
}

#[cfg(test)]
mod tests;

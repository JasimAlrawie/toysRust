//! A made-up extension in this process, to check what is asked of one and what is made of its
//! answers. Real ones live in other processes, which no test starts.
use super::*;

type Text = windows_core::Result<HSTRING>;
fn said(s: &str) -> Text {
    Ok(s.into())
}
fn none<T>() -> windows_core::Result<T> {
    Err(E_NOTIMPL.into())
}

macro_rules! command_parts {
    ($type:ty, $name:literal, $id:literal) => {
        impl INotifyPropChanged_Impl for $type {
            fn PropChanged(&self, _: Ref<TypedEventHandler<IInspectable, IPropChangedEventArgs>>) -> windows_core::Result<i64> {
                Ok(1)
            }
            fn RemovePropChanged(&self, _: i64) -> windows_core::Result<()> {
                Ok(())
            }
        }
        impl ICommand_Impl for $type {
            fn Name(&self) -> Text {
                said($name)
            }
            fn Id(&self) -> Text {
                said($id)
            }
            fn Icon(&self) -> windows_core::Result<IIconInfo> {
                none()
            }
        }
    };
}

#[implement(ICommand, INotifyPropChanged, IInvokableCommand)]
struct Greet;
command_parts!(Greet_Impl, "Greet", "fake.greet");
impl IInvokableCommand_Impl for Greet_Impl {
    fn Invoke(&self, _: Ref<IInspectable>) -> windows_core::Result<ICommandResult> {
        Ok(Ask.into())
    }
}

#[implement(ICommandResult)]
struct Ask;
impl ICommandResult_Impl for Ask_Impl {
    fn Kind(&self) -> windows_core::Result<CommandResultKind> {
        Ok(CommandResultKind::Hide)
    }
    fn Args(&self) -> windows_core::Result<ICommandResultArgs> {
        none()
    }
}

#[implement(ICommandItem, INotifyPropChanged)]
struct Row(ICommand, &'static str);
// Only this test's thread has it.
unsafe impl Send for Row {}
unsafe impl Sync for Row {}
impl INotifyPropChanged_Impl for Row_Impl {
    fn PropChanged(&self, _: Ref<TypedEventHandler<IInspectable, IPropChangedEventArgs>>) -> windows_core::Result<i64> {
        Ok(1)
    }
    fn RemovePropChanged(&self, _: i64) -> windows_core::Result<()> {
        Ok(())
    }
}
impl ICommandItem_Impl for Row_Impl {
    fn Command(&self) -> windows_core::Result<ICommand> {
        Ok(self.0.clone())
    }
    fn MoreCommands(&self) -> windows_core::Result<Array<IContextItem>> {
        none()
    }
    fn Icon(&self) -> windows_core::Result<IIconInfo> {
        none()
    }
    fn Title(&self) -> Text {
        said(self.1)
    }
    fn Subtitle(&self) -> Text {
        said("sub")
    }
}

#[implement(ICommandProvider, IClosable, INotifyItemsChanged)]
struct Fake;
impl IClosable_Impl for Fake_Impl {
    fn Close(&self) -> windows_core::Result<()> {
        Ok(())
    }
}
impl INotifyItemsChanged_Impl for Fake_Impl {
    fn ItemsChanged(&self, _: Ref<TypedEventHandler<IInspectable, IItemsChangedEventArgs>>) -> windows_core::Result<i64> {
        Ok(1)
    }
    fn RemoveItemsChanged(&self, _: i64) -> windows_core::Result<()> {
        Ok(())
    }
}
impl ICommandProvider_Impl for Fake_Impl {
    fn Id(&self) -> Text {
        said("fake")
    }
    fn DisplayName(&self) -> Text {
        said("Fake extension")
    }
    fn Icon(&self) -> windows_core::Result<IIconInfo> {
        none()
    }
    fn Settings(&self) -> windows_core::Result<ICommandSettings> {
        none()
    }
    fn Frozen(&self) -> windows_core::Result<bool> {
        Ok(true)
    }
    fn TopLevelCommands(&self) -> windows_core::Result<Array<ICommandItem>> {
        let mut out = Array::<ICommandItem>::with_len(1);
        out[0] = Some(Row(Greet.into(), "Say hello").into());
        Ok(out)
    }
    fn FallbackCommands(&self) -> windows_core::Result<Array<IFallbackCommandItem>> {
        none()
    }
    fn GetCommand(&self, _: &HSTRING) -> windows_core::Result<ICommand> {
        none()
    }
    fn InitializeWithHost(&self, _: Ref<IExtensionHost>) -> windows_core::Result<()> {
        Ok(())
    }
}

#[test]
fn an_extension_is_listed_and_its_command_run() {
    let (replies, inbox) = mpsc::channel();
    let (requests, _keep) = mpsc::channel();
    let mut objects = Objects::new(Outbox { replies, wake: 0 }, requests);
    let fake: ICommandProvider = Fake.into();
    let provider = objects.provider(&fake, "pkg!ext".into(), "package name").unwrap();
    assert_eq!((provider.id.as_str(), provider.name.as_str()), ("pkg!ext", "Fake extension"));
    let entry = &provider.commands[0];
    assert_eq!((entry.title.as_str(), entry.sub.as_str(), entry.id.as_str(), entry.name.as_str()), ("Say hello", "sub", "fake.greet", "Greet"));
    objects.run(entry.handle).unwrap();
    assert!(matches!(inbox.try_recv().unwrap(), Reply::Done(Outcome::Hide)));
}

#[test]
fn the_extensions_of_this_computer_can_be_listed() {
    // Listing reads their manifests; none of them is started.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    for e in installed().unwrap() {
        assert!(!e.classes.is_empty() && e.id.contains('!'), "{e:?}");
        println!("{e:?}");
    }
}

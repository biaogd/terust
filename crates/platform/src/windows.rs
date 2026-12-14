//! User-only objects shared by the independent desktop and stdio processes.
use std::{
    fs::File,
    io,
    os::windows::{ffi::OsStrExt, io::FromRawHandle},
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_ALL, GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Security::{
        ACL_REVISION, AddAccessAllowedAce, GetTokenInformation, InitializeAcl,
        InitializeSecurityDescriptor, SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
        SetSecurityDescriptorControl, SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    },
    Storage::FileSystem::{
        CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, MoveFileW,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

// Include only the user SID, even when running elevated or in a shared folder.
// The closure must consume the attributes synchronously during creation.
pub fn user_only<T>(
    create: impl FnOnce(&mut SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    let mut token = null_mut();
    // Aligned storage for TOKEN_USER plus a SID (at most 68 bytes), and a
    // separate ACL with one ACCESS_ALLOWED_ACE containing a copy of the SID.
    let mut user = [0usize; 32];
    let mut acl = [0u32; 32];
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let mut size = 0;
    // SAFETY: the OS checks both buffer lengths. All backing storage remains
    // live until create returns. Capture the token query error before closing.
    unsafe {
        check(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let result = check(GetTokenInformation(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut size,
        ));
        CloseHandle(token);
        result?;
        let sid = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let len = size_of_val(&acl) as u32;
        let acl = acl.as_mut_ptr().cast();
        check(InitializeAcl(acl, len, ACL_REVISION))?;
        check(AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL, sid))?;
        let sd = (&raw mut descriptor).cast();
        check(InitializeSecurityDescriptor(sd, 1))?;
        check(SetSecurityDescriptorDacl(sd, 1, acl, 0))?;
        check(SetSecurityDescriptorControl(
            sd,
            SE_DACL_PROTECTED,
            SE_DACL_PROTECTED,
        ))?;
        create(&mut SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        })
    }
}

fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    name.push(0);
    Ok(name)
}

pub fn private_file(path: &Path) -> io::Result<File> {
    let path = wide(path)?;
    user_only(|attrs| {
        // SAFETY: the name and descriptor live through CreateFileW. A new
        // handle is transferred to File exactly once on success.
        unsafe {
            let handle = CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_DELETE,
                attrs,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(File::from_raw_handle(handle))
        }
    })
}

pub fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both names are terminated. MoveFileW refuses existing targets.
    unsafe { check(MoveFileW(from.as_ptr(), to.as_ptr())) }
}

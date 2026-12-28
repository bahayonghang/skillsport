//! 逐级相对已打开的父句柄读取。打开、验属性、枚举和查 PID 全程使用同一个对象。
use super::Status;
use std::{
    fs::File,
    mem::{offset_of, size_of, size_of_val},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Component, Path, Prefix},
    ptr::{null, null_mut},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FileDirectoryInformation, FileProcessIdsUsingFileInformation, NtOpenFile,
            NtQueryDirectoryFile, NtQueryInformationFile, FILE_DIRECTORY_FILE,
            FILE_DIRECTORY_INFORMATION, FILE_NON_DIRECTORY_FILE, FILE_OPEN_REPARSE_POINT,
            FILE_SYNCHRONOUS_IO_NONALERT,
        },
    },
    Win32::{
        Foundation::*,
        Storage::FileSystem::{
            GetDriveTypeW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, SYNCHRONIZE,
        },
        System::{
            Threading::{
                GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            },
            WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
            IO::IO_STATUS_BLOCK,
        },
    },
};

const SHARING: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

fn check(status: NTSTATUS) -> Result<(), Status> {
    match status {
        STATUS_SUCCESS => Ok(()),
        STATUS_INVALID_INFO_CLASS | STATUS_NOT_SUPPORTED | STATUS_INVALID_DEVICE_REQUEST => {
            Err(Status::Unsupported)
        }
        STATUS_ACCESS_DENIED | STATUS_SHARING_VIOLATION => Err(Status::Restricted),
        STATUS_BUFFER_OVERFLOW | STATUS_BUFFER_TOO_SMALL => Err(Status::Partial),
        _ => Err(Status::Expired),
    }
}

pub(super) fn component(name: &str) -> bool {
    !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

pub(super) fn directory(root: &Path) -> Result<File, Status> {
    let mut parts = root.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(Status::Expired);
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(Status::Unsupported);
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(Status::Expired);
    }
    let drive = format!("{}:\\", letter as char);
    let wide = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: 栈内完整的、以 NUL 结尾的盘符根路径。
    if !matches!(
        unsafe { GetDriveTypeW(wide.as_ptr()) },
        DRIVE_FIXED | DRIVE_REMOVABLE
    ) {
        return Err(Status::Unsupported);
    }
    let mut dir = File::options()
        .access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE)
        .share_mode(SHARING)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_OPEN_REPARSE_POINT)
        .open(drive)
        .map_err(|_| Status::Restricted)?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(Status::Expired);
        };
        dir = child(
            &dir,
            name.to_str().ok_or(Status::Expired)?,
            Access::Ancestor,
        )?;
    }
    Ok(dir)
}

pub(super) enum Access {
    Ancestor,
    Directory,
    File,
    Marker,
}

pub(super) fn child(parent: &File, name: &str, access: Access) -> Result<File, Status> {
    if !component(name) {
        return Err(Status::Expired);
    }
    let (kind, extra) = match access {
        Access::Ancestor => (FILE_DIRECTORY_FILE, 0),
        Access::Directory => (FILE_DIRECTORY_FILE, FILE_LIST_DIRECTORY),
        Access::File => (FILE_NON_DIRECTORY_FILE, 0),
        Access::Marker => (FILE_NON_DIRECTORY_FILE, FILE_READ_DATA),
    };
    let mut wide = [0; 255];
    let mut len = 0;
    for unit in name.encode_utf16() {
        *wide.get_mut(len).ok_or(Status::Expired)? = unit;
        len += 1;
    }
    let string = UNICODE_STRING {
        Length: (len * 2) as u16,
        MaximumLength: size_of_val(&wide) as u16,
        Buffer: wide.as_mut_ptr(),
    };
    let attrs = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &string,
        Attributes: OBJ_DONT_REPARSE,
        ..Default::default()
    };
    let mut raw = null_mut();
    // SAFETY: 父目录和名称在同步调用期间存活。只接管返回成功的句柄。
    check(unsafe {
        NtOpenFile(
            &mut raw,
            FILE_READ_ATTRIBUTES | SYNCHRONIZE | extra,
            &attrs,
            &mut IO_STATUS_BLOCK::default(),
            SHARING,
            FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT | kind,
        )
    })?;
    let file = unsafe { File::from_raw_handle(raw) };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: 句柄由 file 持有，info 是可写的完整结构。
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(Status::Restricted);
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (kind == FILE_NON_DIRECTORY_FILE && info.nNumberOfLinks != 1)
    {
        return Err(Status::Expired);
    }
    Ok(file)
}

#[repr(C)]
struct DirectoryItem {
    item: FILE_DIRECTORY_INFORMATION,
    extra: [u16; 256],
}

pub(super) fn next_child(dir: &File) -> Result<Option<(String, bool)>, Status> {
    let mut data = DirectoryItem {
        item: FILE_DIRECTORY_INFORMATION::default(),
        extra: [0; 256],
    };
    loop {
        let mut io = IO_STATUS_BLOCK::default();
        // SAFETY: 同步句柄，每次只读一个目录项，结构尾部预留完整 NTFS 文件名。
        let status = unsafe {
            NtQueryDirectoryFile(
                dir.as_raw_handle(),
                null_mut(),
                None,
                null(),
                &mut io,
                (&raw mut data).cast(),
                size_of_val(&data) as u32,
                FileDirectoryInformation,
                true,
                null(),
                false,
            )
        };
        if status == STATUS_NO_MORE_FILES {
            return Ok(None);
        }
        check(status)?;
        let offset = offset_of!(FILE_DIRECTORY_INFORMATION, FileName);
        let bytes = data.item.FileNameLength as usize;
        if !bytes.is_multiple_of(2)
            || offset + bytes > io.Information
            || io.Information > size_of_val(&data)
        {
            return Err(Status::Partial);
        }
        // SAFETY: 起点按 u16 对齐，长度已按系统实际写入量和缓冲区上限校验。
        let units = unsafe {
            std::slice::from_raw_parts(
                (&raw const data).cast::<u8>().add(offset).cast::<u16>(),
                bytes / 2,
            )
        };
        let name = String::from_utf16(units).map_err(|_| Status::Partial)?;
        if matches!(name.as_str(), "." | "..") {
            continue;
        }
        if data.item.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(Status::Expired);
        }
        return Ok(Some((
            name,
            data.item.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        )));
    }
}

// FILE_PROCESS_IDS_USING_FILE_INFORMATION 的计数后跟指针宽度对齐的 PID 数组。
#[repr(C)]
struct ProcessIds {
    count: u32,
    ids: [usize; 128],
}

pub(super) fn holders(
    file: &File,
    mut add: impl FnMut(u32, u64) -> Result<(), Status>,
) -> Result<(), Status> {
    let mut data = ProcessIds {
        count: 0,
        ids: [0; 128],
    };
    let mut io = IO_STATUS_BLOCK::default();
    let sampled = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Status::Expired)?;
    let sampled = 116_444_736_000_000_000 + (sampled.as_nanos() / 100) as u64;
    // SAFETY: 同步文件句柄，缓冲区长度包括可变长尾部；不读取溢出响应。
    check(unsafe {
        NtQueryInformationFile(
            file.as_raw_handle(),
            &mut io,
            (&raw mut data).cast(),
            size_of_val(&data) as u32,
            FileProcessIdsUsingFileInformation,
        )
    })?;
    let ids = data.ids.get(..data.count as usize).ok_or(Status::Partial)?;
    for (i, &pid) in ids.iter().enumerate() {
        if pid == std::process::id() as usize || ids[..i].contains(&pid) {
            continue;
        }
        let pid = u32::try_from(pid).map_err(|_| Status::Partial)?;
        add(pid, sampled)?;
    }
    Ok(())
}

pub(super) fn program(pid: u32, sampled: u64) -> Result<Option<String>, Status> {
    // SAFETY: 只申请有限查询与零等待状态检查。后续读取始终使用同一进程对象。
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        if std::io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            return Ok(None);
        }
        return Err(Status::Restricted);
    }
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    if unsafe { GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) } == 0 {
        return Err(Status::Restricted);
    }
    let birth = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    if birth > sampled {
        return Ok(None);
    }
    let mut image = [0u16; 1024];
    let mut len = image.len() as u32;
    // SAFETY: len 以 UTF-16 单元计，成功后不含结尾 NUL；只保留基本名。
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, image.as_mut_ptr(), &mut len)
    } == 0
    {
        return Err(Status::Restricted);
    }
    match unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } {
        WAIT_OBJECT_0 => return Ok(None),
        WAIT_TIMEOUT => (),
        _ => return Err(Status::Restricted),
    }
    let basename = image[..len as usize]
        .rsplit(|&c| c == b'\\' as u16)
        .next()
        .unwrap();
    Ok(Some(String::from_utf16_lossy(basename)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_pid_created_after_the_observation() {
        assert!(program(std::process::id(), 0).unwrap().is_none());
        assert!(program(std::process::id(), u64::MAX).unwrap().is_some());
    }

    #[test]
    fn distinguishes_unsupported_from_truncated_and_denied_operations() {
        assert_eq!(check(STATUS_INVALID_INFO_CLASS), Err(Status::Unsupported));
        assert_eq!(check(STATUS_ACCESS_DENIED), Err(Status::Restricted));
        assert_eq!(check(STATUS_BUFFER_OVERFLOW), Err(Status::Partial));
    }
}

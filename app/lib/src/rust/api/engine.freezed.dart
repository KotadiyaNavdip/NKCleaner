// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'engine.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$CleanUpdate {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is CleanUpdate);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'CleanUpdate()';
}


}

/// @nodoc
class $CleanUpdateCopyWith<$Res>  {
$CleanUpdateCopyWith(CleanUpdate _, $Res Function(CleanUpdate) __);
}


/// Adds pattern-matching-related methods to [CleanUpdate].
extension CleanUpdatePatterns on CleanUpdate {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( CleanUpdate_Started value)?  started,TResult Function( CleanUpdate_Item value)?  item,TResult Function( CleanUpdate_Done value)?  done,required TResult orElse(),}){
final _that = this;
switch (_that) {
case CleanUpdate_Started() when started != null:
return started(_that);case CleanUpdate_Item() when item != null:
return item(_that);case CleanUpdate_Done() when done != null:
return done(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( CleanUpdate_Started value)  started,required TResult Function( CleanUpdate_Item value)  item,required TResult Function( CleanUpdate_Done value)  done,}){
final _that = this;
switch (_that) {
case CleanUpdate_Started():
return started(_that);case CleanUpdate_Item():
return item(_that);case CleanUpdate_Done():
return done(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( CleanUpdate_Started value)?  started,TResult? Function( CleanUpdate_Item value)?  item,TResult? Function( CleanUpdate_Done value)?  done,}){
final _that = this;
switch (_that) {
case CleanUpdate_Started() when started != null:
return started(_that);case CleanUpdate_Item() when item != null:
return item(_that);case CleanUpdate_Done() when done != null:
return done(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( PlatformInt64 total)?  started,TResult Function( PlatformInt64 index,  CleanResultItem item)?  item,TResult Function( PlatformInt64 freedBytes,  PlatformInt64 failed,  PlatformInt64 skipped,  bool cancelled)?  done,required TResult orElse(),}) {final _that = this;
switch (_that) {
case CleanUpdate_Started() when started != null:
return started(_that.total);case CleanUpdate_Item() when item != null:
return item(_that.index,_that.item);case CleanUpdate_Done() when done != null:
return done(_that.freedBytes,_that.failed,_that.skipped,_that.cancelled);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( PlatformInt64 total)  started,required TResult Function( PlatformInt64 index,  CleanResultItem item)  item,required TResult Function( PlatformInt64 freedBytes,  PlatformInt64 failed,  PlatformInt64 skipped,  bool cancelled)  done,}) {final _that = this;
switch (_that) {
case CleanUpdate_Started():
return started(_that.total);case CleanUpdate_Item():
return item(_that.index,_that.item);case CleanUpdate_Done():
return done(_that.freedBytes,_that.failed,_that.skipped,_that.cancelled);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( PlatformInt64 total)?  started,TResult? Function( PlatformInt64 index,  CleanResultItem item)?  item,TResult? Function( PlatformInt64 freedBytes,  PlatformInt64 failed,  PlatformInt64 skipped,  bool cancelled)?  done,}) {final _that = this;
switch (_that) {
case CleanUpdate_Started() when started != null:
return started(_that.total);case CleanUpdate_Item() when item != null:
return item(_that.index,_that.item);case CleanUpdate_Done() when done != null:
return done(_that.freedBytes,_that.failed,_that.skipped,_that.cancelled);case _:
  return null;

}
}

}

/// @nodoc


class CleanUpdate_Started extends CleanUpdate {
  const CleanUpdate_Started({required this.total}): super._();
  

 final  PlatformInt64 total;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CleanUpdate_StartedCopyWith<CleanUpdate_Started> get copyWith => _$CleanUpdate_StartedCopyWithImpl<CleanUpdate_Started>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is CleanUpdate_Started&&(identical(other.total, total) || other.total == total));
}


@override
int get hashCode {
    return Object.hash(runtimeType,total);
}

@override
String toString() {
    return 'CleanUpdate.started(total: $total)';
}


}

/// @nodoc
abstract mixin class $CleanUpdate_StartedCopyWith<$Res> implements $CleanUpdateCopyWith<$Res> {
  factory $CleanUpdate_StartedCopyWith(CleanUpdate_Started value, $Res Function(CleanUpdate_Started) _then) = _$CleanUpdate_StartedCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 total
});




}
/// @nodoc
class _$CleanUpdate_StartedCopyWithImpl<$Res>
    implements $CleanUpdate_StartedCopyWith<$Res> {
  _$CleanUpdate_StartedCopyWithImpl(this._self, this._then);

  final CleanUpdate_Started _self;
  final $Res Function(CleanUpdate_Started) _then;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? total = null,}) {
  return _then(CleanUpdate_Started(
total: null == total ? _self.total : total // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CleanUpdate_Item extends CleanUpdate {
  const CleanUpdate_Item({required this.index, required this.item}): super._();
  

 final  PlatformInt64 index;
 final  CleanResultItem item;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CleanUpdate_ItemCopyWith<CleanUpdate_Item> get copyWith => _$CleanUpdate_ItemCopyWithImpl<CleanUpdate_Item>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is CleanUpdate_Item&&(identical(other.index, index) || other.index == index)&&(identical(other.item, item) || other.item == item));
}


@override
int get hashCode {
    return Object.hash(runtimeType,index,item);
}

@override
String toString() {
    return 'CleanUpdate.item(index: $index, item: $item)';
}


}

/// @nodoc
abstract mixin class $CleanUpdate_ItemCopyWith<$Res> implements $CleanUpdateCopyWith<$Res> {
  factory $CleanUpdate_ItemCopyWith(CleanUpdate_Item value, $Res Function(CleanUpdate_Item) _then) = _$CleanUpdate_ItemCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 index, CleanResultItem item
});




}
/// @nodoc
class _$CleanUpdate_ItemCopyWithImpl<$Res>
    implements $CleanUpdate_ItemCopyWith<$Res> {
  _$CleanUpdate_ItemCopyWithImpl(this._self, this._then);

  final CleanUpdate_Item _self;
  final $Res Function(CleanUpdate_Item) _then;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? index = null,Object? item = null,}) {
  return _then(CleanUpdate_Item(
index: null == index ? _self.index : index // ignore: cast_nullable_to_non_nullable
as PlatformInt64,item: null == item ? _self.item : item // ignore: cast_nullable_to_non_nullable
as CleanResultItem,
  ));
}


}

/// @nodoc


class CleanUpdate_Done extends CleanUpdate {
  const CleanUpdate_Done({required this.freedBytes, required this.failed, required this.skipped, required this.cancelled}): super._();
  

 final  PlatformInt64 freedBytes;
 final  PlatformInt64 failed;
 final  PlatformInt64 skipped;
 final  bool cancelled;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CleanUpdate_DoneCopyWith<CleanUpdate_Done> get copyWith => _$CleanUpdate_DoneCopyWithImpl<CleanUpdate_Done>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is CleanUpdate_Done&&(identical(other.freedBytes, freedBytes) || other.freedBytes == freedBytes)&&(identical(other.failed, failed) || other.failed == failed)&&(identical(other.skipped, skipped) || other.skipped == skipped)&&(identical(other.cancelled, cancelled) || other.cancelled == cancelled));
}


@override
int get hashCode {
    return Object.hash(runtimeType,freedBytes,failed,skipped,cancelled);
}

@override
String toString() {
    return 'CleanUpdate.done(freedBytes: $freedBytes, failed: $failed, skipped: $skipped, cancelled: $cancelled)';
}


}

/// @nodoc
abstract mixin class $CleanUpdate_DoneCopyWith<$Res> implements $CleanUpdateCopyWith<$Res> {
  factory $CleanUpdate_DoneCopyWith(CleanUpdate_Done value, $Res Function(CleanUpdate_Done) _then) = _$CleanUpdate_DoneCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 freedBytes, PlatformInt64 failed, PlatformInt64 skipped, bool cancelled
});




}
/// @nodoc
class _$CleanUpdate_DoneCopyWithImpl<$Res>
    implements $CleanUpdate_DoneCopyWith<$Res> {
  _$CleanUpdate_DoneCopyWithImpl(this._self, this._then);

  final CleanUpdate_Done _self;
  final $Res Function(CleanUpdate_Done) _then;

/// Create a copy of CleanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? freedBytes = null,Object? failed = null,Object? skipped = null,Object? cancelled = null,}) {
  return _then(CleanUpdate_Done(
freedBytes: null == freedBytes ? _self.freedBytes : freedBytes // ignore: cast_nullable_to_non_nullable
as PlatformInt64,failed: null == failed ? _self.failed : failed // ignore: cast_nullable_to_non_nullable
as PlatformInt64,skipped: null == skipped ? _self.skipped : skipped // ignore: cast_nullable_to_non_nullable
as PlatformInt64,cancelled: null == cancelled ? _self.cancelled : cancelled // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$ScanUpdate {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'ScanUpdate()';
}


}

/// @nodoc
class $ScanUpdateCopyWith<$Res>  {
$ScanUpdateCopyWith(ScanUpdate _, $Res Function(ScanUpdate) __);
}


/// Adds pattern-matching-related methods to [ScanUpdate].
extension ScanUpdatePatterns on ScanUpdate {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ScanUpdate_Progress value)?  progress,TResult Function( ScanUpdate_Project value)?  project,TResult Function( ScanUpdate_Candidate value)?  candidate,TResult Function( ScanUpdate_Tool value)?  tool,TResult Function( ScanUpdate_Done value)?  done,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ScanUpdate_Progress() when progress != null:
return progress(_that);case ScanUpdate_Project() when project != null:
return project(_that);case ScanUpdate_Candidate() when candidate != null:
return candidate(_that);case ScanUpdate_Tool() when tool != null:
return tool(_that);case ScanUpdate_Done() when done != null:
return done(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ScanUpdate_Progress value)  progress,required TResult Function( ScanUpdate_Project value)  project,required TResult Function( ScanUpdate_Candidate value)  candidate,required TResult Function( ScanUpdate_Tool value)  tool,required TResult Function( ScanUpdate_Done value)  done,}){
final _that = this;
switch (_that) {
case ScanUpdate_Progress():
return progress(_that);case ScanUpdate_Project():
return project(_that);case ScanUpdate_Candidate():
return candidate(_that);case ScanUpdate_Tool():
return tool(_that);case ScanUpdate_Done():
return done(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ScanUpdate_Progress value)?  progress,TResult? Function( ScanUpdate_Project value)?  project,TResult? Function( ScanUpdate_Candidate value)?  candidate,TResult? Function( ScanUpdate_Tool value)?  tool,TResult? Function( ScanUpdate_Done value)?  done,}){
final _that = this;
switch (_that) {
case ScanUpdate_Progress() when progress != null:
return progress(_that);case ScanUpdate_Project() when project != null:
return project(_that);case ScanUpdate_Candidate() when candidate != null:
return candidate(_that);case ScanUpdate_Tool() when tool != null:
return tool(_that);case ScanUpdate_Done() when done != null:
return done(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( PlatformInt64 dirsScanned,  String current)?  progress,TResult Function( ProjectItem field0)?  project,TResult Function( CandidateItem field0)?  candidate,TResult Function( ToolUsageItem field0)?  tool,TResult Function( ScanSummary field0)?  done,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ScanUpdate_Progress() when progress != null:
return progress(_that.dirsScanned,_that.current);case ScanUpdate_Project() when project != null:
return project(_that.field0);case ScanUpdate_Candidate() when candidate != null:
return candidate(_that.field0);case ScanUpdate_Tool() when tool != null:
return tool(_that.field0);case ScanUpdate_Done() when done != null:
return done(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( PlatformInt64 dirsScanned,  String current)  progress,required TResult Function( ProjectItem field0)  project,required TResult Function( CandidateItem field0)  candidate,required TResult Function( ToolUsageItem field0)  tool,required TResult Function( ScanSummary field0)  done,}) {final _that = this;
switch (_that) {
case ScanUpdate_Progress():
return progress(_that.dirsScanned,_that.current);case ScanUpdate_Project():
return project(_that.field0);case ScanUpdate_Candidate():
return candidate(_that.field0);case ScanUpdate_Tool():
return tool(_that.field0);case ScanUpdate_Done():
return done(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( PlatformInt64 dirsScanned,  String current)?  progress,TResult? Function( ProjectItem field0)?  project,TResult? Function( CandidateItem field0)?  candidate,TResult? Function( ToolUsageItem field0)?  tool,TResult? Function( ScanSummary field0)?  done,}) {final _that = this;
switch (_that) {
case ScanUpdate_Progress() when progress != null:
return progress(_that.dirsScanned,_that.current);case ScanUpdate_Project() when project != null:
return project(_that.field0);case ScanUpdate_Candidate() when candidate != null:
return candidate(_that.field0);case ScanUpdate_Tool() when tool != null:
return tool(_that.field0);case ScanUpdate_Done() when done != null:
return done(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class ScanUpdate_Progress extends ScanUpdate {
  const ScanUpdate_Progress({required this.dirsScanned, required this.current}): super._();
  

 final  PlatformInt64 dirsScanned;
 final  String current;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScanUpdate_ProgressCopyWith<ScanUpdate_Progress> get copyWith => _$ScanUpdate_ProgressCopyWithImpl<ScanUpdate_Progress>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate_Progress&&(identical(other.dirsScanned, dirsScanned) || other.dirsScanned == dirsScanned)&&(identical(other.current, current) || other.current == current));
}


@override
int get hashCode {
    return Object.hash(runtimeType,dirsScanned,current);
}

@override
String toString() {
    return 'ScanUpdate.progress(dirsScanned: $dirsScanned, current: $current)';
}


}

/// @nodoc
abstract mixin class $ScanUpdate_ProgressCopyWith<$Res> implements $ScanUpdateCopyWith<$Res> {
  factory $ScanUpdate_ProgressCopyWith(ScanUpdate_Progress value, $Res Function(ScanUpdate_Progress) _then) = _$ScanUpdate_ProgressCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 dirsScanned, String current
});




}
/// @nodoc
class _$ScanUpdate_ProgressCopyWithImpl<$Res>
    implements $ScanUpdate_ProgressCopyWith<$Res> {
  _$ScanUpdate_ProgressCopyWithImpl(this._self, this._then);

  final ScanUpdate_Progress _self;
  final $Res Function(ScanUpdate_Progress) _then;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? dirsScanned = null,Object? current = null,}) {
  return _then(ScanUpdate_Progress(
dirsScanned: null == dirsScanned ? _self.dirsScanned : dirsScanned // ignore: cast_nullable_to_non_nullable
as PlatformInt64,current: null == current ? _self.current : current // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class ScanUpdate_Project extends ScanUpdate {
  const ScanUpdate_Project(this.field0): super._();
  

 final  ProjectItem field0;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScanUpdate_ProjectCopyWith<ScanUpdate_Project> get copyWith => _$ScanUpdate_ProjectCopyWithImpl<ScanUpdate_Project>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate_Project&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'ScanUpdate.project(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $ScanUpdate_ProjectCopyWith<$Res> implements $ScanUpdateCopyWith<$Res> {
  factory $ScanUpdate_ProjectCopyWith(ScanUpdate_Project value, $Res Function(ScanUpdate_Project) _then) = _$ScanUpdate_ProjectCopyWithImpl;
@useResult
$Res call({
 ProjectItem field0
});




}
/// @nodoc
class _$ScanUpdate_ProjectCopyWithImpl<$Res>
    implements $ScanUpdate_ProjectCopyWith<$Res> {
  _$ScanUpdate_ProjectCopyWithImpl(this._self, this._then);

  final ScanUpdate_Project _self;
  final $Res Function(ScanUpdate_Project) _then;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(ScanUpdate_Project(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as ProjectItem,
  ));
}


}

/// @nodoc


class ScanUpdate_Candidate extends ScanUpdate {
  const ScanUpdate_Candidate(this.field0): super._();
  

 final  CandidateItem field0;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScanUpdate_CandidateCopyWith<ScanUpdate_Candidate> get copyWith => _$ScanUpdate_CandidateCopyWithImpl<ScanUpdate_Candidate>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate_Candidate&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'ScanUpdate.candidate(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $ScanUpdate_CandidateCopyWith<$Res> implements $ScanUpdateCopyWith<$Res> {
  factory $ScanUpdate_CandidateCopyWith(ScanUpdate_Candidate value, $Res Function(ScanUpdate_Candidate) _then) = _$ScanUpdate_CandidateCopyWithImpl;
@useResult
$Res call({
 CandidateItem field0
});




}
/// @nodoc
class _$ScanUpdate_CandidateCopyWithImpl<$Res>
    implements $ScanUpdate_CandidateCopyWith<$Res> {
  _$ScanUpdate_CandidateCopyWithImpl(this._self, this._then);

  final ScanUpdate_Candidate _self;
  final $Res Function(ScanUpdate_Candidate) _then;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(ScanUpdate_Candidate(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as CandidateItem,
  ));
}


}

/// @nodoc


class ScanUpdate_Tool extends ScanUpdate {
  const ScanUpdate_Tool(this.field0): super._();
  

 final  ToolUsageItem field0;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScanUpdate_ToolCopyWith<ScanUpdate_Tool> get copyWith => _$ScanUpdate_ToolCopyWithImpl<ScanUpdate_Tool>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate_Tool&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'ScanUpdate.tool(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $ScanUpdate_ToolCopyWith<$Res> implements $ScanUpdateCopyWith<$Res> {
  factory $ScanUpdate_ToolCopyWith(ScanUpdate_Tool value, $Res Function(ScanUpdate_Tool) _then) = _$ScanUpdate_ToolCopyWithImpl;
@useResult
$Res call({
 ToolUsageItem field0
});




}
/// @nodoc
class _$ScanUpdate_ToolCopyWithImpl<$Res>
    implements $ScanUpdate_ToolCopyWith<$Res> {
  _$ScanUpdate_ToolCopyWithImpl(this._self, this._then);

  final ScanUpdate_Tool _self;
  final $Res Function(ScanUpdate_Tool) _then;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(ScanUpdate_Tool(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as ToolUsageItem,
  ));
}


}

/// @nodoc


class ScanUpdate_Done extends ScanUpdate {
  const ScanUpdate_Done(this.field0): super._();
  

 final  ScanSummary field0;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ScanUpdate_DoneCopyWith<ScanUpdate_Done> get copyWith => _$ScanUpdate_DoneCopyWithImpl<ScanUpdate_Done>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is ScanUpdate_Done&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'ScanUpdate.done(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $ScanUpdate_DoneCopyWith<$Res> implements $ScanUpdateCopyWith<$Res> {
  factory $ScanUpdate_DoneCopyWith(ScanUpdate_Done value, $Res Function(ScanUpdate_Done) _then) = _$ScanUpdate_DoneCopyWithImpl;
@useResult
$Res call({
 ScanSummary field0
});




}
/// @nodoc
class _$ScanUpdate_DoneCopyWithImpl<$Res>
    implements $ScanUpdate_DoneCopyWith<$Res> {
  _$ScanUpdate_DoneCopyWithImpl(this._self, this._then);

  final ScanUpdate_Done _self;
  final $Res Function(ScanUpdate_Done) _then;

/// Create a copy of ScanUpdate
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(ScanUpdate_Done(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as ScanSummary,
  ));
}


}

// dart format on

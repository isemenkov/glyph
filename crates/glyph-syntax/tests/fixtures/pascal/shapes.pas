{ Shapes unit }
unit Shapes;

{$mode objfpc}{$H+}

interface

uses
  Classes, SysUtils;

const
  MaxSides = 12;
  Mask = $FF;
  Greeting = 'it''s ' + #13#10;

type
  TColor = (clRed, clGreen, clBlue);

  TPoint = record
    X, Y: Integer;
  end;

  IShape = interface
    ['{6B0A1E62-3C4D-4F5A-9B8C-1D2E3F4A5B6C}']
    function Area: Double;
  end;

  TShape = class(TInterfacedObject, IShape)
  private
    FName: string;
    FColor: TColor;
  protected
    procedure SetName(const AValue: string); virtual;
  public
    constructor Create(const AName: string);
    destructor Destroy; override;
    function Area: Double; virtual; abstract;
    property Name: string read FName write SetName;
  end;

  generic TList<T> = class
  public
    procedure Add(const AItem: T);
  end;

  TShapes = specialize TList<TShape>;

procedure Draw(AShape: TShape; var ACount: Integer);

implementation

(* Shape methods *)

constructor TShape.Create(const AName: string);
begin
  inherited Create;
  FName := AName;
end;

destructor TShape.Destroy;
begin
  inherited Destroy;
end;

procedure TShape.SetName(const AValue: string);
begin
  if AValue = '' then
    raise Exception.Create('empty name')
  else
    FName := AValue;
end;

procedure TList.Add(const AItem: T);
begin
end;

procedure Draw(AShape: TShape; var ACount: Integer);
var
  I: Integer;
  Total: Double;

  function Scaled(AValue: Double): Double;
  begin
    Result := AValue * 1.5;
  end;

begin
  // sum the areas
  Total := 0;
  for I := 1 to 10 do
    Total := Total + Scaled(AShape.Area);
  case ACount of
    0: Exit;
    1..5: Inc(ACount);
  else
    ACount := 0;
  end;
  with AShape do
    WriteLn(Name);
  try
    repeat
      Dec(ACount);
    until ACount <= 0;
  except
    on E: Exception do
      WriteLn(E.Message);
  end;
  try
    WriteLn(Total:0:2);
  finally
    ACount := 0;
  end;
end;

initialization
  WriteLn('loaded');

end.
